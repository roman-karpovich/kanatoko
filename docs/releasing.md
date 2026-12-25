# Releasing Kanatoko

How to build, check and publish a release from a clean checkout. A tag starts
the [release workflow](../.github/workflows/release.yml), which publishes to
crates.io and creates the GitHub release.

## Access you need

| Task | Access |
| --- | --- |
| Prepare and check a release | None. A fork is enough |
| Publish | Write access to the GitHub repository, to push the branch and the tag |
| Yank a version, or add an owner | Owner of the `kanatoko` crate on crates.io |
| Replace the publishing token | Admin of the GitHub repository and owner of the crate |

The workflow publishes from the GitHub environment `release`, with the secret
`CARGO_REGISTRY_TOKEN` stored there. This is the only thing a release needs that
is not in the repository. If the secret is absent, the workflow tries crates.io
[trusted publishing](https://crates.io/docs/trusted-publishing) instead, which
has to be set up on crates.io first.

## Branches and versions

Each Soroban protocol has its own major version and branch. Version `30.1.2`
comes from `sdk-30`, `29.1.3` from `sdk-29`. The workflow rejects a tag whose
commit is not on the matching branch.

| Version | When |
| --- | --- |
| Patch, `30.1.3` | Fixes, dependency updates, a new SDK release of the same major |
| Minor, `30.2.0` | New API or a new default |
| Major, `31.0.0` | A new Soroban protocol |
| `31.0.0-rc.1` | A release candidate. The SDK, Host and ledger snapshot need exact `=` pins, and the SDK and snapshot pins must be equal |
| `31.0.0-alpha.1` | GitHub prerelease only, never published to crates.io |

A fix that affects several protocols is released from each branch separately.
The workflow file differs between branches, so read the one on the branch you
release from.

## Prepare

You need Git, Rust through [rustup](https://rustup.rs) and a C compiler. The
repository pins Rust 1.91.0. Examples use version 30.1.3.

```sh
git clone https://github.com/roman-karpovich/kanatoko.git
cd kanatoko
git switch sdk-30
git switch -c release/30.1.3
```

1. Set `version` in `Cargo.toml`.
2. Run `cargo check`, so that `Cargo.lock` gets the new version.
3. Add a section to `CHANGELOG.md` with the version and date. Say what a user has
   to do, or that nothing changes for them.
4. For a new SDK release, update the lockfile and add the version to the
   `consumer-sdk` list in `.github/workflows/ci.yml`:

   ```sh
   cargo update -p soroban-sdk --precise 30.1.0
   cargo update -p soroban-ledger-snapshot --precise 30.1.0
   ```

## Check

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo test --locked --all-features
cargo test --locked --no-default-features --features host-30
cargo test --locked --no-default-features
RUSTDOCFLAGS="-D warnings" cargo doc --locked --all-features --no-deps
cargo publish --locked --dry-run
```

The tests use committed captures and make no network requests. The ignored tests
refresh those captures and are not part of a release. The last command needs a
clean Git tree. It builds the package without uploading it, and warns about
yanked dependencies in the lockfile; replace those before you go on.

**This is where a rehearsal stops.** Nothing so far has changed anything public.

## Publish

A version on crates.io cannot be replaced or deleted, only yanked.

1. Merge the release branch into `sdk-30` and wait for CI to pass on that commit.
2. Tag that exact commit and push the tag:

   ```sh
   git switch sdk-30
   git pull --ff-only
   git tag -a v30.1.3 -m 30.1.3
   git push origin v30.1.3
   ```

3. Watch the **Release** workflow. It repeats the checks, resolves the
   dependencies again without the lockfile, publishes, compares the crates.io
   checksum with the archive it built, and creates the GitHub release.

## Confirm

In an empty directory:

```sh
cargo new --lib consumer && cd consumer
cargo add --dev kanatoko@=30.1.3
cargo test
```

Then check that the [crate](https://crates.io/crates/kanatoko),
[docs.rs](https://docs.rs/kanatoko) and the
[GitHub release](https://github.com/roman-karpovich/kanatoko/releases) show the
new version.

## When something goes wrong

| Problem | What to do |
| --- | --- |
| The `verify` job failed | Nothing was published. Fix it on the branch. Delete the tag if it was pushed, then tag the new commit |
| Publishing failed, or a later job did | Run the Release workflow by hand with the same tag. It continues if crates.io already has the same archive, and stops if the archive differs |
| crates.io refused the token | Create a token limited to publishing `kanatoko`, store it in the `release` environment, and run the workflow again |
| A published version is broken | Release a fixed patch, then run `cargo yank --version 30.1.3 kanatoko`. Existing lockfiles keep working |

Never move a tag after its version is on crates.io.

## A new protocol

1. Create `sdk-31` from the newest branch.
2. Set the major version, and the SDK, Host and ledger snapshot requirements, to 31.
3. Add `31` to the list of majors in `release.yml`.
4. Capture new fixtures from a network that runs the protocol. Keep the old ones
   that test rejection of another protocol.
5. Update the version tables in `README.md`.
6. Publish release candidates while the SDK is a candidate, and `31.0.0` once the
   stable SDK is out.
