//! Code that a scenario supplies through the SDK is local: replaying it does
//! not need the fixture to know its hash, address or storage.
#![cfg(all(feature = "capture", kanatoko_protocol_30_fixtures))]

use kanatoko::soroban_sdk::{
    symbol_short,
    testutils::{Address as _, ContractFunctionSet},
    Address, BytesN, ContractExecutable, Env, IntoVal, TryFromVal, Val,
};
use kanatoko::{mainnet, AutoRunError, CaptureError, PreviewAuth, ScenarioFork};

const BUNDLE: &str = "fixtures/mainnet/soroswap-xlm-usdc/auto-capture.json";
const XLM: &str = "CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA";

mod stateful {
    use kanatoko::soroban_sdk;

    soroban_sdk::contractimport!(file = "fixtures/wasm/kanatoko_stateful_fixture.wasm");
}

mod legacy_v25 {
    use kanatoko::soroban_sdk;

    soroban_sdk::contractimport!(file = "fixtures/wasm/kanatoko_legacy_v25_fixture.wasm");
}

/// A contract defined in the test itself. The `#[contract]` macros need
/// `unsafe`, which this crate forbids, so the dispatch is written by hand.
struct NativeCounter;

impl ContractFunctionSet for NativeCounter {
    fn call(&self, function: &str, env: Env, args: &[Val]) -> Option<Val> {
        let key = symbol_short!("count");
        let storage = env.storage().persistent();
        match function {
            "__constructor" => {
                storage.set(&key, &u32::try_from_val(&env, &args[0]).unwrap());
                Some(().into_val(&env))
            }
            "bump" => {
                let next = storage.get::<_, u32>(&key).unwrap_or(0) + 1;
                storage.set(&key, &next);
                Some(next.into_val(&env))
            }
            _ => None,
        }
    }
}

fn offline(scenario: impl for<'a> Fn(&ScenarioFork<'a>)) -> Result<(), AutoRunError> {
    mainnet().cache(BUNDLE).offline().run(scenario).map(|_| ())
}

fn is_unknown_keys(result: &Result<(), AutoRunError>) -> bool {
    matches!(
        result,
        Err(AutoRunError::Capture(
            CaptureError::UnknownLedgerKeys { .. }
        ))
    )
}

#[test]
fn registered_wasm_replays_offline_without_being_captured() {
    offline(|fork| {
        let env = fork.env();
        env.mock_all_auths();
        // More than one, so that later generated addresses are covered too.
        for initial in [3_i64, 5, 8] {
            let id = env.register(stateful::WASM, (initial,));
            let client = stateful::Client::new(env, &id);
            assert_eq!(client.increment(&4), initial + 4);
            assert_eq!(client.get(), initial + 4);
        }
        // It shares the ledger with the captured contracts.
        assert_eq!(fork.invoke::<u32>(&fork.contract(XLM), "decimals", ()), 7);
    })
    .unwrap();
}

#[test]
fn registered_native_contract_replays_offline_without_being_captured() {
    offline(|fork| {
        for initial in 0..5_u32 {
            let id = fork.env().register(NativeCounter, (initial,));
            assert_eq!(fork.invoke::<u32>(&id, "bump", ()), initial + 1);
            assert_eq!(fork.invoke::<u32>(&id, "bump", ()), initial + 2);
        }
    })
    .unwrap();
}

#[test]
fn uploaded_wasm_replays_offline_without_being_captured() {
    offline(|fork| {
        let env = fork.env();
        let hash = env.deployer().upload_contract_wasm(legacy_v25::WASM);
        assert_eq!(
            env.deployer().upload_contract_wasm(legacy_v25::WASM),
            hash,
            "uploading the same code again must be a no-op"
        );
    })
    .unwrap();
}

#[test]
fn registered_contract_can_be_previewed_offline() {
    offline(|fork| {
        let id = fork.env().register(stateful::WASM, (3_i64,));
        let report = fork
            .preview(&id, "increment", (4_i64,), PreviewAuth::Record)
            .unwrap();
        assert_eq!(report.result::<i64>(fork.env()).unwrap(), 7);
        assert_eq!(fork.invoke::<i64>(&id, "get", ()), 3);
    })
    .unwrap();
}

/// A hash that nothing in the scenario supplied may exist on the network, so
/// the fixture must still be refused as incomplete.
#[test]
fn code_that_the_scenario_did_not_supply_stays_unknown() {
    let result = offline(|fork| {
        let env = fork.env();
        env.mock_all_auths();
        let deployer = Address::generate(env);
        let hash = BytesN::from_array(env, &[7; 32]);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            env.deployer()
                .with_address(deployer, BytesN::from_array(env, &[0; 32]))
                .deploy_contract(ContractExecutable::Wasm(hash), ())
        }));
        assert!(result.is_err());
    });
    assert!(is_unknown_keys(&result), "{result:?}");
}

#[test]
fn uncaptured_network_contract_stays_unknown() {
    let result = offline(|fork| {
        let missing = fork.contract("CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC");
        assert!(fork.try_invoke::<u32>(&missing, "decimals", ()).is_err());
    });
    assert!(is_unknown_keys(&result), "{result:?}");
}

/// Balances of a local contract live in the token contract, which is captured
/// network state: anyone may have sent tokens to that address.
#[test]
fn token_balance_of_a_registered_contract_stays_network_state() {
    let result = offline(|fork| {
        let id = fork.env().register(NativeCounter, (0_u32,));
        for _ in 0..40 {
            let other = fork.env().register(NativeCounter, (0_u32,));
            assert_ne!(other, id);
        }
        let last = fork.env().register(NativeCounter, (0_u32,));
        let _ = fork.try_invoke::<i128>(&fork.contract(XLM), "balance", (last,));
    });
    assert!(is_unknown_keys(&result), "{result:?}");
}
