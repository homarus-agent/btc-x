//! Golden file tests for the `gen/` tools.
//!
//! Every fixture in `tests/fixtures/` was captured from the matching
//! `btc-py-scripts/gen/*.py` script, so these tests assert that the Rust ports
//! reproduce the Python implementation exactly — keys, addresses, extended keys
//! and all.
//!
//! # One intentional deviation
//!
//! `fixtures/m-86h-0h-0h-i.json` has its `derivation` values rewritten.
//! The Python script derives `m/86'/0'/0'/0/{i}` but prints `m/86'/0'/0'/{i}`;
//! the fixture records the path the keys were really produced from.
//!
//! Fixture key names are normalised to the shared JSON naming convention
//! (for example `address_type` -> `script_type`, `wif` -> `private_key_wif`);
//! the values are unchanged.

use std::path::{Path, PathBuf};

use btcx_gen::{brain_wallet, keygen_01, mnemonic, spec, template, ExtendedKey, Result};
use serde_json::Value;

/// The public test mnemonic shared by every fixture.
const TEST_MNEMONIC: &str = mnemonic::DEFAULT_MNEMONIC;

/// The passphrase used by `Brain_wallet.py`'s test.
const BRAIN_WALLET_PASSPHRASE: &str = "testpass";

/// Number of addresses captured in the `m-...` fixtures.
const DERIVATION_COUNT: usize = 3;

fn fixture(name: &str) -> Value {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let contents = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&contents)
        .unwrap_or_else(|error| panic!("failed to parse {}: {error}", path.display()))
}

/// Asserts two serialised documents are equal, reporting the first difference.
fn assert_matches(tool: &str, actual: &Value, expected: &Value) {
    if actual == expected {
        return;
    }
    panic!(
        "{tool} does not match its golden fixture\n  actual:   {actual}\n  expected: {expected}"
    );
}

/// Runs every `m-...` derivation tool and compares it with its fixture.
#[test]
fn derivation_tools_match_the_python_reference() {
    let tools: [(&str, spec::DerivationSpec); 8] = [
        ("m-0-i", spec::M_0_I),
        ("m-0h-0-i", spec::M_0H_0_I),
        ("m-0h-0h-0h", spec::M_0H_0H_0H),
        ("m-44h-0h-0h-0", spec::M_44H_0H_0H_0),
        ("m-44h-0h-0h-0-i", spec::M_44H_0H_0H_0_I),
        ("m-49h-0h-0h-0-i", spec::M_49H_0H_0H_0_I),
        ("m-84h-0h-0h-0-i", spec::M_84H_0H_0H_0_I),
        ("m-86h-0h-0h-i", spec::M_86H_0H_0H_I),
    ];

    for (name, spec) in tools {
        let report = spec
            .run(TEST_MNEMONIC, "", DERIVATION_COUNT)
            .unwrap_or_else(|error| panic!("{name} failed to derive: {error}"));
        let actual = serde_json::to_value(&report).expect("serialises");
        assert_matches(name, &actual, &fixture(&format!("{name}.json")));
    }
}

/// Runs the template walk and compares every Python-recorded template with the
/// fixture.
///
/// The walk also covers templates that have no Python counterpart, so groups
/// are matched by template name rather than by position.
#[test]
fn all_address_types_matches_the_python_reference() {
    let groups = all_types(1).expect("derives");
    let expected = fixture("All_address_types.json");
    let expected_groups = expected["templates"]
        .as_array()
        .expect("fixture has a templates array");

    for expected_group in expected_groups {
        let name = expected_group["template"]
            .as_str()
            .expect("fixture group has a template name");
        let actual = groups
            .templates
            .iter()
            .find(|group| group.template == name)
            .unwrap_or_else(|| panic!("template {name} is missing from all-address-types"));
        let actual = serde_json::to_value(actual).expect("serialises");

        assert_matches(name, &actual, expected_group);
    }
}

/// Runs the brain wallet derivation and compares it with the Python fixture.
#[test]
fn brain_wallet_matches_the_python_reference() {
    let wallet = brain_wallet::derive(BRAIN_WALLET_PASSPHRASE).expect("derives");
    let actual = serde_json::to_value(&wallet).expect("serialises");

    assert_matches("Brain_wallet", &actual, &fixture("Brain_wallet.json"));
}

/// Runs the v0.1 key generator against the Python fixture for private key 1.
#[test]
fn keygen_01_matches_the_python_reference() {
    let secret = keygen_01::parse_secret("1").expect("valid key");
    let report = keygen_01::build(&secret).expect("builds");
    let actual = serde_json::to_value(&report).expect("serialises");

    assert_matches("keygen_01", &actual, &fixture("keygen_01.json"));
}

/// Checks that an invalid mnemonic is rejected rather than silently derived.
#[test]
fn invalid_mnemonics_are_rejected() {
    let outcome = spec::M_44H_0H_0H_0_I.run("not a real mnemonic phrase", "", 1);

    assert!(
        outcome.is_err(),
        "expected an invalid mnemonic to be rejected"
    );
}

/// Helper mirroring the `all-address-types` binary's logic.
fn all_types(count: usize) -> Result<btcx_gen::TemplateReport> {
    let seed = mnemonic::seed(TEST_MNEMONIC, "")?;
    let master = ExtendedKey::master(&seed)?;

    Ok(btcx_gen::TemplateReport {
        templates: template::build_groups(&master, count)?,
    })
}
