//! Replay every versioned physical command seed on the production engine.
#[path = "../../../tests/verification/fuzz/fuzz_targets/commands.rs"]
mod commands;

#[test]
fn replay_versioned_physical_inputs() {
    let seeds = include_str!("../../../tests/verification/fuzz/seeds.tsv");
    assert!(!seeds.trim().is_empty());
    for line in seeds.lines() {
        let (name, hex) = line.split_once('\t').unwrap();
        assert!(hex.len().is_multiple_of(2), "{name}");
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        commands::check(&bytes);
    }
}
