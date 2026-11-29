#![no_main]
#[path = "../calibration.rs"]
mod calibration;
use libfuzzer_sys::fuzz_target;
fuzz_target!(|input: &[u8]| calibration::check(input));
