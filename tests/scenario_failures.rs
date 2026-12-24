#![cfg(all(feature = "capture", kanatoko_protocol_30_fixtures))]

//! What a user reads when an offline scenario needs state the fixture lacks.
//! The failing scenarios run in a child test process so that its real stderr
//! can be checked.

use std::process::Command;

use kanatoko::{mainnet, AutoRunError, CaptureError};

const CAPTURE: &str = "fixtures/mainnet/soroswap-xlm-usdc/auto-capture.json";
const UNCAPTURED: &str = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM";

#[test]
fn offline_replay_names_the_missing_ledger_entry_and_how_to_add_it() {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_invokes_an_uncaptured_contract"])
        .args(["--ignored", "--nocapture"])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();

    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("the fixture captured at ledger 65645613 does not contain 1 ledger entry"),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("instance of contract {UNCAPTURED}")),
        "{stderr}"
    );
    assert!(stderr.contains("drop `.offline()`"), "{stderr}");
}

#[test]
#[ignore = "run by offline_replay_names_the_missing_ledger_entry_and_how_to_add_it"]
fn child_invokes_an_uncaptured_contract() {
    let result = mainnet().cache(CAPTURE).offline().run(|fork| {
        let contract = fork.contract(UNCAPTURED);
        let _ = fork.try_invoke::<u32>(&contract, "decimals", ());
    });

    assert!(matches!(
        result,
        Err(AutoRunError::Capture(CaptureError::UnknownLedgerKeys {
            count: 1
        }))
    ));
}
