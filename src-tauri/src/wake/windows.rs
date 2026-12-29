//! Absolute UTC timers include time spent suspended. Windows 8+ relative
//! timers don't. The unnamed handle exists only in this instance of Watcher.
use super::{windows_power, PowerSource, Scheduler};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError, ERROR_NOT_SUPPORTED},
    System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        Threading::{CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer},
    },
};

#[derive(Default)]
pub struct Platform {
    timer: Option<OwnedHandle>,
}
impl Scheduler for Platform {
    fn power_source(&self) -> PowerSource {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: the API writes a single caller-owned structure and retains no pointer.
        let success = unsafe { GetSystemPowerStatus(&mut status) } != 0;
        windows_power(success.then_some(status.ACLineStatus))
    }
    fn authorized(&mut self) -> bool {
        true
    }
    fn set(&mut self, at: Option<i64>) -> bool {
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
    fn stop(&mut self) {
        self.set(None);
    }
}
