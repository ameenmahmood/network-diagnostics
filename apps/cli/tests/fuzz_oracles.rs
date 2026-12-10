//! Stable preparation checks, NOT a coverage-guided fuzzing campaign.
#[path = "../../../tools/fuzz_oracles.rs"]
mod oracle;
use oracle::{MAX_INPUT_BYTES, PRIVATE_CANARY, Verdict, parse_input, replay_input};

const VALID: [&[u8]; 3] = [
    include_bytes!("../../../tools/fuzz_templates/seeds/redacted.json"),
    include_bytes!("../../../tools/fuzz_templates/seeds/sensitive.json"),
    include_bytes!("../../../tools/fuzz_templates/seeds/gap.json"),
];
#[test]
fn synthetic_seeds_exercise_both_prepared_targets() {
    for data in VALID {
        assert!(String::from_utf8_lossy(data).contains(PRIVATE_CANARY));
        assert_eq!(parse_input(data), Verdict::Accepted);
        assert_eq!(replay_input(data), Verdict::Accepted);
    }
    for data in [
        b"".as_slice(),
        b"{".as_slice(),
        include_bytes!("../../../tools/fuzz_templates/seeds/invalid.json").as_slice(),
    ] {
        assert_eq!(parse_input(data), Verdict::Rejected);
        assert_eq!(replay_input(data), Verdict::Rejected);
    }
}
#[test]
fn campaign_bound_is_explicit_and_separate_from_parser_rejection() {
    let bytes = vec![b' '; MAX_INPUT_BYTES + 1];
    assert_eq!(parse_input(&bytes), Verdict::SkippedByCampaignLimit);
    assert_eq!(replay_input(&bytes), Verdict::SkippedByCampaignLimit);
    assert_eq!(parse_input(&bytes[..MAX_INPUT_BYTES]), Verdict::Rejected);
    assert_eq!(replay_input(&bytes[..MAX_INPUT_BYTES]), Verdict::Rejected);
}
#[test]
fn large_accepted_seed_uses_the_nonfragmented_oracle_branch() {
    let mut bytes = VALID[0].to_vec();
    bytes.resize(65537, b' ');
    assert_eq!(parse_input(&bytes), Verdict::Accepted);
    assert_eq!(replay_input(&bytes), Verdict::Accepted);
}
#[test]
fn deterministic_mutation_smoke_checks_target_assertions_without_coverage_claims() {
    for seed in VALID {
        for index in (0..seed.len()).step_by(31) {
            let mut data = seed.to_vec();
            data[index] ^= 0x80;
            let _ = parse_input(&data);
            let _ = replay_input(&data);
        }
    }
}
