//! Ordinary unit tests: each one starts from a freshly deployed version 2.
//! `points-v2-broken` runs this same file.

use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    Address, Env,
};

use crate::{Points, PointsClient};

fn deploy(env: &Env) -> PointsClient<'_> {
    env.mock_all_auths();
    let admin = Address::generate(env);
    PointsClient::new(env, &env.register(Points, (admin,)))
}

#[test]
fn a_new_account_has_no_points() {
    let env = Env::default();
    let points = deploy(&env);
    let user = Address::generate(&env);

    assert_eq!(points.balance(&user), 0);
    assert_eq!(points.last_award(&user), 0);
    assert_eq!(points.total(), 0);
}

#[test]
fn awards_add_up_and_record_their_time() {
    let env = Env::default();
    let points = deploy(&env);
    let user = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    points.award(&user, &100);
    env.ledger().set_timestamp(2_000);
    points.award(&user, &50);

    assert_eq!(points.balance(&user), 150);
    assert_eq!(points.last_award(&user), 2_000);
    assert_eq!(points.total(), 150);
}
