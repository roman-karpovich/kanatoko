//! Runs the contract's own upgrade on captured state and compares what its
//! getters return before and after.

use kanatoko::{
    soroban_sdk::{Address, Env, String},
    CaptureBuilder, CapturedFixture,
};

mod v1 {
    use kanatoko::soroban_sdk;
    soroban_sdk::contractimport!(file = "../wasm/points_v1.wasm");
}
mod v2 {
    use kanatoko::soroban_sdk;
    soroban_sdk::contractimport!(file = "../wasm/points_v2.wasm");
}
mod v2_broken {
    use kanatoko::soroban_sdk;
    soroban_sdk::contractimport!(file = "../wasm/points_v2_broken.wasm");
}

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../fixtures/points.json");
const NETWORK: &str = "Standalone Network ; February 2017";

// Printed by setup.sh. The accounts were generated for this example.
const POINTS: &str = "CCX5JXHXQKAKJWFDR7QXYTMWJ2W2X6R2ET5CE32RZIY5KOFBRNUGODZI";
const ALICE: &str = "GD4NXXLWLQFKEDLVJ75K75JQPXKMHUST7PTKYLPGXBM6AQOKC65W3XG5";
const BOB: &str = "GDHG2UHJFQZAUGQF7ITE6UNLNH7ONWF7RHON6ZCKZI2PA6VI2O2UNBAG";

/// Everything that an upgrade must not change.
#[derive(Debug, PartialEq)]
struct Readings {
    admin: String,
    total: i128,
    alice: i128,
    bob: i128,
}

/// Version 1 bindings are enough: the getters keep their signatures, and calls
/// run whatever code the contract has at that moment.
fn points(env: &Env) -> v1::Client<'_> {
    v1::Client::new(env, &Address::from_str(env, POINTS))
}

fn read(env: &Env) -> Readings {
    let points = points(env);
    Readings {
        admin: points.admin().to_string(),
        total: points.total(),
        alice: points.balance(&Address::from_str(env, ALICE)),
        bob: points.balance(&Address::from_str(env, BOB)),
    }
}

/// Uploads the new build and lets the contract upgrade itself.
fn upgrade(env: &Env, wasm: &[u8]) {
    let new_wasm_hash = env.deployer().upload_contract_wasm(wasm);
    env.mock_all_auths();
    points(env).upgrade(&new_wasm_hash);
}

fn fixture() -> CapturedFixture {
    CapturedFixture::from_file(FIXTURE, NETWORK).unwrap()
}

fn rehearse_version_2(env: &Env) {
    let before = read(env);
    assert_eq!((before.total, before.alice, before.bob), (1550, 1250, 300));

    upgrade(env, v2::WASM);
    assert_eq!(read(env), before);

    // The new build also keeps working on the old records.
    let (alice, bob) = (Address::from_str(env, ALICE), Address::from_str(env, BOB));
    let upgraded = v2::Client::new(env, &points(env).address);
    upgraded.award(&alice, &10);
    assert_eq!(upgraded.balance(&alice), 1260);
    assert_eq!(upgraded.last_award(&alice), env.ledger().timestamp());
    assert_eq!(upgraded.last_award(&bob), 0);
    assert_eq!(upgraded.total(), 1560);
}

#[test]
fn version_2_keeps_every_reading() {
    fixture().replay(rehearse_version_2).unwrap();
}

/// The unit tests of this build pass. On captured state it loses every balance
/// while the total still counts them.
#[test]
fn the_broken_version_2_is_rejected() {
    fixture()
        .replay(|env| {
            let before = read(env);
            upgrade(env, v2_broken::WASM);
            let after = read(env);

            assert_ne!(after, before);
            assert_eq!((after.total, after.alice, after.bob), (1550, 0, 0));
        })
        .unwrap();
}

/// `mock_all_auths` accepts every signature, so check separately that the
/// contract asks for one.
#[test]
fn an_upgrade_needs_the_admin() {
    fixture()
        .replay(|env| {
            let before = read(env);
            let new_wasm_hash = env.deployer().upload_contract_wasm(v2::WASM);
            assert!(points(env).try_upgrade(&new_wasm_hash).is_err());
            assert_eq!(read(env), before);
        })
        .unwrap();
}

/// Records the fixture from the network that setup.sh prepared. It holds what
/// this one scenario touches; the other tests need nothing else.
#[test]
#[ignore = "needs the local network from setup.sh"]
fn refresh_fixture() {
    let url = std::env::var("RPC_URL").unwrap_or("http://localhost:8000/rpc".to_owned());
    CaptureBuilder::rpc(url, NETWORK)
        .unwrap()
        .capture(rehearse_version_2)
        .unwrap()
        .write_file(FIXTURE)
        .unwrap();
}
