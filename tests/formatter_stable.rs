//! Written fixtures match what Prettier would write with its default options,
//! so that a host repository's format check accepts them.
#![cfg(all(feature = "capture", kanatoko_protocol_30_fixtures))]

use std::fs;

use kanatoko::CapturedFixture;

const MAINNET: (&str, &str) = (
    "fixtures/mainnet/soroswap-xlm-usdc/auto-capture.json",
    "Public Global Stellar Network ; September 2015",
);
const TESTNET: (&str, &str) = (
    "fixtures/testnet/native-xlm-p30/auto-capture.json",
    "Test SDF Network ; September 2015",
);

fn rewrite((path, passphrase): (&str, &str), label: &str) -> String {
    let output = std::env::temp_dir().join(format!(
        "kanatoko-formatter-{label}-{}.json",
        std::process::id()
    ));
    CapturedFixture::from_file(path, passphrase)
        .unwrap()
        .write_file(&output)
        .unwrap();
    // Loading checks every digest.
    CapturedFixture::from_file(&output, passphrase).unwrap();
    let written = fs::read_to_string(&output).unwrap();
    fs::remove_file(output).unwrap();
    written
}

/// The committed files predate this format and stay as they are, because their
/// READMEs record their hashes. Prettier 3.10.3 changes exactly this in them.
#[test]
fn a_written_fixture_needs_no_reformatting() {
    let original = fs::read_to_string(TESTNET.0).unwrap();
    assert_eq!(rewrite(TESTNET, "testnet"), original + "\n");

    let original = fs::read_to_string(MAINNET.0).unwrap();
    let expanded = "\"signer_sponsoring_i_ds\": [\n                        null,\n                        null,\n                        null,\n                        null\n                      ],";
    assert_eq!(original.matches(expanded).count(), 1);
    assert_eq!(
        rewrite(MAINNET, "mainnet"),
        original.replace(
            expanded,
            "\"signer_sponsoring_i_ds\": [null, null, null, null],"
        ) + "\n"
    );
}

/// Digests cover the ledger entries, not the text of the file.
#[test]
fn a_reformatted_fixture_still_verifies() {
    let original = fs::read_to_string(TESTNET.0).unwrap();
    let mut tabs = String::new();
    for line in original.lines() {
        let text = line.trim_start();
        tabs += &"\t".repeat((line.len() - text.len()) / 2);
        tabs += text;
        tabs += "\r\n";
    }
    let path = std::env::temp_dir().join(format!("kanatoko-tabs-{}.json", std::process::id()));
    fs::write(&path, tabs).unwrap();
    let loaded = CapturedFixture::from_file(&path, TESTNET.1);
    fs::remove_file(path).unwrap();
    assert!(loaded.is_ok());
}
