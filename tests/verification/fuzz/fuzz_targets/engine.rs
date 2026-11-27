#![no_main]
use libfuzzer_sys::fuzz_target;
mod commands;
fuzz_target!(|input: &[u8]| commands::check(input));
