//! Absolute UTC timers include time spent suspended. Windows 8+ relative
//! timers don't. The unnamed handle exists only in this instance of Watcher.
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError, ERROR_NOT_SUPPORTED, INVALID_HANDLE_VALUE},
    System::{
        Power::{
            PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
        },
        Threading::{
            CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer,
            POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
        },
    },
};

#[derive(Default)]
pub struct Platform {
    timer: Option<OwnedHandle>,
    request: Option<Hold>,
}
impl Platform {
    pub fn authorized(&mut self) -> bool {
        true
    }
    pub fn set(&mut self, at: Option<i64>) -> bool {
        if let Some(timer) = self.timer.take() {
            // SAFETY: Watcher owns the only handle. Closing also disarms on exit.
            unsafe {
                CancelWaitableTimer(timer.as_raw_handle());
            }
        }
        let Some(at) = at else { return true };
        let Some(time) = super::file_time(at) else {
            return false;
        };
        // SAFETY: no name, child inheritance, callbacks or borrowed pointers
        // retained after SetWaitableTimer returns.
        unsafe {
            let handle = CreateWaitableTimerW(null(), 1, null());
            if handle.is_null() {
                return false;
            }
            let timer = OwnedHandle::from_raw_handle(handle);
            SetLastError(0);
            let ok = SetWaitableTimer(handle, &time, 0, None, null(), 1);
            if ok == 0 || GetLastError() == ERROR_NOT_SUPPORTED {
                CancelWaitableTimer(handle);
                return false;
            }
            self.timer = Some(timer)
        }
        true
    }
    pub fn hold(&mut self, brief: bool, _lid: bool) -> bool {
        if !brief {
            self.request = None
        } else if self.request.is_none() {
            self.request = Hold::acquire()
        }
        self.request.is_some()
    }
    pub fn stop(&mut self) {
        self.set(None);
        self.request = None;
    }
}
pub struct Hold(OwnedHandle);
impl Hold {
    pub fn acquire() -> Option<Self> {
        let mut text: Vec<u16> = "Watcher is checking a usage reset\0"
            .encode_utf16()
            .collect();
        let reason = REASON_CONTEXT {
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: text.as_mut_ptr(),
            },
        };
        // SAFETY: PowerCreateRequest copies the live, NUL-terminated reason.
        // A process-owned request can safely be released on a different async thread.
        unsafe {
            let raw = PowerCreateRequest(&reason);
            if raw.is_null() || raw == INVALID_HANDLE_VALUE {
                return None;
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            if PowerSetRequest(raw, PowerRequestSystemRequired) == 0 {
                return None;
            }
            Some(Self(handle))
        }
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        // SAFETY: the request and its handle outlive this call.
        unsafe {
            PowerClearRequest(self.0.as_raw_handle(), PowerRequestSystemRequired);
        }
    }
}
