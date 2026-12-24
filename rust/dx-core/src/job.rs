//! Win32 Job Object accounting (`CreateJobObjectW` / `AssignProcessToJobObject`).
//!
//! The job is used purely for resource accounting and child-process grouping:
//! no limit flag is ever set (in particular not
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), so closing the handle — or the UI
//! process exiting — never terminates the Engine. `dx-shell` assigns the
//! spawned Engine process to a job so the About page can show its current
//! peak memory and CPU time without asking the Engine over IPC.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (never set by this module).
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
/// `JobObjectBasicAccountingInformation`.
const JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION: i32 = 1;
/// `JobObjectExtendedLimitInformation`.
const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
/// `PROCESS_SET_QUOTA | PROCESS_TERMINATE`.
const PROCESS_ASSIGN_ACCESS: u32 = 0x0100 | 0x0001;

/// Accounting snapshot of a job object.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JobStats {
    /// Processes currently assigned to the job.
    pub active_processes: u32,
    /// Processes ever assigned to the job.
    pub total_processes: u32,
    /// Total user-mode CPU time of all processes, in milliseconds.
    pub total_user_ms: u64,
    /// Total kernel-mode CPU time of all processes, in milliseconds.
    pub total_kernel_ms: u64,
    /// Peak commit charge of the job, in bytes.
    pub peak_memory_bytes: u64,
    /// Whether `KILL_ON_JOB_CLOSE` is set (always `false` for this module).
    pub kill_on_close: bool,
}

#[repr(C)]
struct JobBasicLimitInfo {
    per_job_user_time_limit: i64,
    per_process_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[repr(C)]
struct JobExtendedLimitInfo {
    basic_limit_information: JobBasicLimitInfo,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

#[repr(C)]
struct JobBasicAccountingInfo {
    total_user_time: i64,
    total_kernel_time: i64,
    this_period_total_user_time: i64,
    this_period_total_kernel_time: i64,
    total_page_fault_count: u32,
    total_processes: u32,
    active_processes: u32,
    total_terminated_processes: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> isize;
    fn AssignProcessToJobObject(job: isize, process: isize) -> i32;
    fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> isize;
    fn GetCurrentProcess() -> isize;
    fn QueryInformationJobObject(
        job: isize,
        info_class: i32,
        info: *mut c_void,
        info_len: u32,
        return_len: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}

/// Owned, unnamed Job Object used for accounting only.
pub struct JobAccounting {
    handle: isize,
}

// SAFETY: the job handle is a kernel object usable from any thread; no thread
// affinity or borrowed state is stored in the struct.
unsafe impl Send for JobAccounting {}
// SAFETY: see above; queries only read kernel state.
unsafe impl Sync for JobAccounting {}

impl JobAccounting {
    /// Creates an anonymous job object (no kill-on-close, no limits).
    #[must_use]
    pub fn create() -> Option<Self> {
        // SAFETY: null attributes and name create an anonymous job.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle == 0 {
            None
        } else {
            Some(Self { handle })
        }
    }

    /// Assigns another process to the job. Returns `false` when the process
    /// cannot be opened or assigned (for example after it exited).
    #[must_use]
    pub fn assign_pid(&self, pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        // SAFETY: OpenProcess returns a handle owned by this module or 0.
        let process = unsafe { OpenProcess(PROCESS_ASSIGN_ACCESS, 0, pid) };
        if process == 0 {
            return false;
        }
        // SAFETY: both handles are valid; the job keeps the process until it exits.
        let assigned = unsafe { AssignProcessToJobObject(self.handle, process) } != 0;
        // SAFETY: close the handle opened above.
        unsafe { CloseHandle(process) };
        assigned
    }

    /// Assigns the calling process to the job. Useful for tests and tools that
    /// want to account their own child processes.
    #[must_use]
    pub fn assign_current(&self) -> bool {
        // SAFETY: GetCurrentProcess returns a pseudo handle that needs no close.
        let process = unsafe { GetCurrentProcess() };
        // SAFETY: both handles are valid.
        unsafe { AssignProcessToJobObject(self.handle, process) != 0 }
    }

    /// Reads the accounting snapshot; `None` when the query fails.
    #[must_use]
    pub fn query(&self) -> Option<JobStats> {
        let mut basic = JobBasicAccountingInfo {
            total_user_time: 0,
            total_kernel_time: 0,
            this_period_total_user_time: 0,
            this_period_total_kernel_time: 0,
            total_page_fault_count: 0,
            total_processes: 0,
            active_processes: 0,
            total_terminated_processes: 0,
        };
        let basic_len = u32::try_from(std::mem::size_of::<JobBasicAccountingInfo>()).ok()?;
        // SAFETY: `basic` is writable and its size is passed exactly.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle,
                JOB_OBJECT_BASIC_ACCOUNTING_INFORMATION,
                std::ptr::addr_of_mut!(basic).cast::<c_void>(),
                basic_len,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        let mut extended = JobExtendedLimitInfo {
            basic_limit_information: JobBasicLimitInfo {
                per_job_user_time_limit: 0,
                per_process_user_time_limit: 0,
                limit_flags: 0,
                minimum_working_set_size: 0,
                maximum_working_set_size: 0,
                active_process_limit: 0,
                affinity: 0,
                priority_class: 0,
                scheduling_class: 0,
            },
            io_info: IoCounters {
                read_operation_count: 0,
                write_operation_count: 0,
                other_operation_count: 0,
                read_transfer_count: 0,
                write_transfer_count: 0,
                other_transfer_count: 0,
            },
            process_memory_limit: 0,
            job_memory_limit: 0,
            peak_process_memory_used: 0,
            peak_job_memory_used: 0,
        };
        let extended_len = u32::try_from(std::mem::size_of::<JobExtendedLimitInfo>()).ok()?;
        // SAFETY: `extended` is writable and its size is passed exactly.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                std::ptr::addr_of_mut!(extended).cast::<c_void>(),
                extended_len,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        // LARGE_INTEGER time values are 100 ns units.
        let to_ms = |ticks: i64| u64::try_from(ticks / 10_000).unwrap_or(0);
        Some(JobStats {
            active_processes: basic.active_processes,
            total_processes: basic.total_processes,
            total_user_ms: to_ms(basic.total_user_time),
            total_kernel_ms: to_ms(basic.total_kernel_time),
            peak_memory_bytes: extended.peak_job_memory_used as u64,
            kill_on_close: extended.basic_limit_information.limit_flags
                & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                != 0,
        })
    }

    /// Raw job handle (for diagnostics and tests).
    #[must_use]
    pub fn handle(&self) -> isize {
        self.handle
    }
}

impl Drop for JobAccounting {
    fn drop(&mut self) {
        // SAFETY: the handle was created by CreateJobObjectW and never closed.
        unsafe { CloseHandle(self.handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_is_created_without_kill_on_close() {
        let job = JobAccounting::create().expect("job object");
        assert_ne!(job.handle(), 0);
        let stats = job.query().expect("query empty job");
        assert!(
            !stats.kill_on_close,
            "accounting job must not kill on close"
        );
        assert_eq!(stats.active_processes, 0);
        assert_eq!(stats.total_processes, 0);
    }

    #[test]
    fn job_reports_the_assigned_process() {
        let job = JobAccounting::create().expect("job object");
        assert!(job.assign_pid(std::process::id()), "assign current pid");
        let stats = job.query().expect("query job");
        assert!(stats.active_processes >= 1);
        assert!(stats.total_processes >= 1);
        assert!(stats.peak_memory_bytes > 0, "peak memory must be reported");
    }

    #[test]
    fn assigning_an_unknown_process_fails_cleanly() {
        let job = JobAccounting::create().expect("job object");
        assert!(!job.assign_pid(0));
        assert!(!job.assign_pid(u32::MAX));
    }
}
