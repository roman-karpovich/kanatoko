//! Version 1: the build that is deployed and holds state.
#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, BytesN, ContractExecutable, Env};

#[contracttype]
pub enum DataKey {
    Admin,
    Total,
    Balance(Address),
}

#[contract]
pub struct Points;

#[contractimpl]
impl Points {
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Total, &0_i128);
    }

    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }

    pub fn total(env: Env) -> i128 {
        env.storage().instance().get(&DataKey::Total).unwrap()
    }

    pub fn balance(env: Env, of: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Balance(of))
            .unwrap_or(0)
    }

    pub fn award(env: Env, to: Address, amount: u32) {
        Self::admin(env.clone()).require_auth();
        let balance = Self::balance(env.clone(), to.clone()) + i128::from(amount);
        let total = Self::total(env.clone()) + i128::from(amount);
        env.storage()
            .persistent()
            .set(&DataKey::Balance(to), &balance);
        env.storage().instance().set(&DataKey::Total, &total);
    }

    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        Self::admin(env.clone()).require_auth();
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(new_wasm_hash));
    }
}
