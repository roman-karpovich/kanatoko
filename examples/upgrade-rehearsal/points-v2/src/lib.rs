//! Version 2: remembers when an account last received points.
//!
//! The balance moves into a new record under a new key. An account that has no
//! record yet still has its balance under the key that version 1 used.
#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, BytesN, ContractExecutable, Env};

#[contracttype]
pub enum DataKey {
    Admin,
    Total,
    /// Written by version 1 only.
    Balance(Address),
    Account(Address),
}

#[contracttype]
pub struct Account {
    pub balance: i128,
    pub last_award: u64,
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
        account(&env, of).balance
    }

    /// Ledger time of the last award, or 0 if version 2 has not seen one.
    pub fn last_award(env: Env, of: Address) -> u64 {
        account(&env, of).last_award
    }

    pub fn award(env: Env, to: Address, amount: u32) {
        Self::admin(env.clone()).require_auth();
        let updated = Account {
            balance: account(&env, to.clone()).balance + i128::from(amount),
            last_award: env.ledger().timestamp(),
        };
        let total = Self::total(env.clone()) + i128::from(amount);
        env.storage()
            .persistent()
            .set(&DataKey::Account(to), &updated);
        env.storage().instance().set(&DataKey::Total, &total);
    }

    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        Self::admin(env.clone()).require_auth();
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(new_wasm_hash));
    }
}

fn account(env: &Env, of: Address) -> Account {
    let storage = env.storage().persistent();
    storage
        .get(&DataKey::Account(of.clone()))
        .unwrap_or_else(|| Account {
            balance: storage.get(&DataKey::Balance(of)).unwrap_or(0),
            last_award: 0,
        })
}

#[cfg(test)]
mod test;
