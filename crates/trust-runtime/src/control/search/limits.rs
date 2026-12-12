//! The isolated worker's memory limit, 1 GiB (protocol annex E8.1): its address space on Linux,
//! which the operating system limits, and its allocations elsewhere, which the program's allocator
//! holds to the budget. A worker without either refuses to run.
const LIMIT: usize = 1_073_741_824;
pub(super) fn available() -> bool {
    cfg!(target_os = "linux") || crate::memory_budget::reporting()
}
#[cfg(target_os = "linux")]
pub(super) fn apply() -> Result<u64, String> {
    use nix::sys::resource::{getrlimit, rlim_t, setrlimit, Resource};
    let (_, hard) = getrlimit(Resource::RLIMIT_AS).map_err(|e| e.to_string())?;
    // `rlim_t` is 32 bits wide on 32-bit Linux, such as ARMv7's, and 1 GiB fits it.
    let limit = hard.min(rlim_t::try_from(LIMIT).map_err(|e| e.to_string())?);
    setrlimit(Resource::RLIMIT_AS, limit, limit)
        .map_err(|e| format!("worker memory limit unavailable: {e}"))?;
    let (actual, _) = getrlimit(Resource::RLIMIT_AS).map_err(|e| e.to_string())?;
    #[allow(
        clippy::useless_conversion,
        reason = "`rlim_t` is `u32` on 32-bit Linux"
    )]
    let actual = u64::from(actual);
    Ok(actual)
}
#[cfg(not(target_os = "linux"))]
pub(super) fn apply() -> Result<u64, String> {
    let limit = crate::memory_budget::limit(LIMIT)?;
    u64::try_from(limit).map_err(|e| e.to_string())
}
