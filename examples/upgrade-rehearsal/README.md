# Rehearse a contract upgrade

Unit tests start from a freshly deployed contract. An upgrade does not: the new
code meets storage that the old code wrote, and no constructor runs. This
example captures the state of a deployed contract, lets the contract upgrade
itself to a new build, and compares what its getters return before and after.

Run it from this directory. The fixture and the WASM files are committed, so no
network is needed:

```sh
cargo test
```

## The upgrade

`points-v1` stores each balance as a number under `Balance(address)`. Version 2
also records the time of the last award, so it stores a record with both values
under a new key, `Account(address)`.

| Build | Accounts without a new record | Unit tests | Rehearsal |
| --- | --- | --- | --- |
| `points-v2` | reads the old balance | pass | passes |
| `points-v2-broken` | starts at 0 | pass | fails |

Both builds run the same unit tests, in `points-v2/src/test.rs`. They cannot
tell the builds apart, because none of them has version 1 storage to read.

## The rehearsal

This is the core of [`rehearsal/tests/rehearsal.rs`](rehearsal/tests/rehearsal.rs):

```rust,ignore
let before = read(env);

let new_wasm_hash = env.deployer().upload_contract_wasm(wasm);
env.mock_all_auths();
points(env).upgrade(&new_wasm_hash);

assert_eq!(read(env), before);
```

`read` calls the getters through the version 1 client. With the broken build,
the comparison shows the loss:

```text
assertion `left == right` failed
  left: Readings { admin: String(GAWJ...), total: 1550, alice: 0, bob: 0 }
 right: Readings { admin: String(GAWJ...), total: 1550, alice: 1250, bob: 300 }
```

The total still counts the points, so a check of the total alone would pass.
Compare every value that users or other contracts rely on.

## Do this for your contract

1. **List what must not change.** Put the getters into one struct, as
   `Readings` does. Include accounts that hold state, not only totals.
2. **Capture.** Run the scenario once against the network with `mainnet()` or
   `testnet()` and a `.cache(path)`, or with `CaptureBuilder` as here. The
   fixture holds what this run touches, including keys that only the new build
   reads.
3. **Use your own upgrade function.** `fork.replace_wasm` also puts new code at
   an address, but it skips the contract's own checks. If your upgrade has a
   separate `migrate` call or a timelock, run those steps too.
4. **Use the contract after the upgrade.** Write to an old account and read it
   again. A read can work while the first write loses data.
5. **Check authorization separately.** `mock_all_auths` accepts every signature.
   `an_upgrade_needs_the_admin` calls `upgrade` without it.
6. **Look at the fixture before you publish it.** It is a copy of ledger entries
   and can contain personal data that the contract stores.

A rebuilt contract replays against the same fixture: code uploaded in the test
is local. If the replay ends with `UnknownLedgerKeys`, the new build or a new
test touches entries that were not captured, so capture again.

## What it does not show

The rehearsal runs in a local Soroban Host. It does not cover transaction fees
and resource limits, signatures, or entries that are archived on the network by
the time of the real upgrade. It checks the accounts you name and no others.

## Refresh the files

The accounts in the fixture were generated for this example on a local network.
Nothing in it comes from a public network.

Build the contracts with Rust 1.92.0 and Stellar CLI 30.0.1:

```sh
for package in points-v1 points-v2 points-v2-broken; do
  RUSTUP_TOOLCHAIN=1.92.0 stellar contract build \
    --package "$package" --out-dir wasm --optimize --locked
done
```

Start a local network, create the state, and copy the three printed addresses
into `rehearsal/tests/rehearsal.rs`:

```sh
docker run -d --rm -p 127.0.0.1:8000:8000 --name kanatoko-upgrade-example \
  stellar/quickstart:testing --local
./setup.sh
```

Then record the fixture and stop the network:

```sh
cargo test -p rehearsal -- --ignored
docker stop kanatoko-upgrade-example
```

The committed fixture was recorded at ledger 429 of a Protocol 30 network from
`stellar/quickstart@sha256:228ce30e9e523213c0ed15ec0069283017a183f8745c4676b24c017f311046bf`.
