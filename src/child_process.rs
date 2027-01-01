//! Supervision for short-lived Git and deterministic check processes only.
//! Interactive provider sessions and user applications are never assigned.
use std::process::{Child, Command};
pub(crate) fn prepare(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
}
#[cfg(windows)]
pub(crate) struct Group(Option<std::os::windows::io::OwnedHandle>);
#[cfg(windows)]
impl Group {
    pub fn attach(child: &Child) -> Self {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
        // SAFETY: unnamed job with default ACL, owned handle closed exactly once.
        // A host may prohibit nested jobs. Never terminate an enclosing job.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Self(None);
            }
            let owner = OwnedHandle::from_raw_handle(job);
            Self((AssignProcessToJobObject(job, child.as_raw_handle()) != 0).then_some(owner))
        }
    }
    pub fn stop(&self, child: &mut Child) {
        use std::os::windows::io::AsRawHandle;
        if let Some(job) = &self.0 {
            // SAFETY: only our newly created, still-owned job is addressed.
            unsafe {
                windows_sys::Win32::System::JobObjects::TerminateJobObject(job.as_raw_handle(), 1);
            }
        }
        let _ = child.kill();
    }
}
#[cfg(unix)]
pub(crate) struct Group;
#[cfg(unix)]
impl Group {
    pub fn attach(_: &Child) -> Self {
        Self
    }
    pub fn stop(&self, child: &mut Child) {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        // SAFETY: the child is still ours and unreaped. prepare made its
        // group ID identical to its pid. Never signal the caller's group.
        if let Ok(pid) = i32::try_from(child.id())
            && pid > 1
        {
            unsafe {
                kill(-pid, 9);
            }
        }
        let _ = child.kill();
    }
}
