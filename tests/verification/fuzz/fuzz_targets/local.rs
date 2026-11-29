//! Stable rustc adapter for systems with Clang's libFuzzer runtime.
#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(calibration_target)]
#[path = "../calibration.rs"]
mod inputs;
#[cfg(not(calibration_target))]
#[path = "commands.rs"]
mod inputs;

/// Check one command stream supplied by the libFuzzer runtime.
///
/// # Safety
/// For nonempty inputs, the caller supplies a readable buffer of at least
/// `size` bytes that remains valid and unmodified for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn LLVMFuzzerTestOneInput(data: *const u8, size: usize) -> i32 {
    let input = if size == 0 {
        &[]
    } else {
        // SAFETY: libFuzzer owns the buffer for the lifetime of this callback.
        unsafe { std::slice::from_raw_parts(data, size) }
    };
    inputs::check(input);
    0
}
