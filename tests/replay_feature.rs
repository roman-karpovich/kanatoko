//! The `replay` feature replays saved fixtures without the network packages of
//! `capture`. CI runs this file with only that feature enabled.
#![cfg(all(feature = "replay", kanatoko_protocol_30_fixtures))]

use std::path::Path;

use kanatoko::{mainnet, multihost, AutoRunError, CacheStatus, CaptureError};

const BUNDLE: &str = "fixtures/mainnet/soroswap-xlm-usdc/auto-capture.json";
const XLM: &str = "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA";

#[test]
fn replays_a_saved_fixture_offline() {
    let run = mainnet()
        .cache(BUNDLE)
        .offline()
        .run(|fork| {
            assert_eq!(fork.invoke::<u32>(&fork.contract(XLM), "decimals", ()), 7);
        })
        .unwrap();

    assert_eq!(run.cache_status(), CacheStatus::Hit);
}

#[test]
fn replays_a_saved_fixture_through_the_multihost_session() {
    let protocol = multihost::replay(Path::new(BUNDLE), &[], |fork| fork.protocol_version());

    assert_eq!(protocol, 30);
}

#[test]
fn offline_replay_rejects_an_uncaptured_read_even_if_the_call_error_is_handled() {
    let result = mainnet().cache(BUNDLE).offline().run(|fork| {
        let missing = fork.contract("CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4");
        assert!(fork.try_invoke::<u32>(&missing, "decimals", ()).is_err());
    });

    assert!(matches!(
        result,
        Err(AutoRunError::Capture(CaptureError::UnknownLedgerKeys {
            count: 1
        }))
    ));
}

#[cfg(not(feature = "capture"))]
#[test]
fn an_online_run_names_the_missing_feature() {
    let error = mainnet().cache(BUNDLE).run(|_| {}).err().unwrap();

    let message = error.to_string();
    assert!(message.contains("`capture` feature"), "{message}");
    assert!(message.contains(".offline()"), "{message}");
}
