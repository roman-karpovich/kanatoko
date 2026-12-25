# Kanatoko and other ways to test on network state

Several tools run Soroban contracts against state from a live network. They
differ in how you use them and in how much of a real transaction they reproduce.

This page was written by Kanatoko's author from public documentation on
25 December 2026. Corrections are welcome as
[issues](https://github.com/roman-karpovich/kanatoko/issues).

## Which one to use

| You want to | Use |
| --- | --- |
| Test against one or two contracts whose addresses you know, or against a past ledger | [Soroban SDK snapshots](https://developers.stellar.org/docs/build/guides/testing/fork-testing) |
| Commit a Rust test with its captured state, and have it fail if it reads anything the capture lacks | Kanatoko |
| Rehearse signed transactions and their fees, run existing scripts against a local RPC server, or test from TypeScript | [Soroban Sim](https://github.com/theahaco/soroban-sim) |
| Explore live state from a Rust test, with entries fetched as they are needed, or see a call tree | [soroban-fork](https://github.com/lobotomoe/soroban-fork) |

They can be combined: for example, Kanatoko for regression tests in CI and
Soroban Sim for a rehearsal of the deployment itself.

## What each one does

| | SDK snapshot | Kanatoko | Soroban Sim | soroban-fork |
| --- | --- | --- | --- | --- |
| Used from | Rust tests, with the Stellar CLI for the capture | Rust tests | Command line, RPC server, browser, Rust, Vitest | Rust tests, RPC server |
| Finds the contracts a call reaches | No, you list the addresses | Yes, by running the test | Yes, reads them as needed | Yes, reads them as needed |
| Repeats a run offline | Yes | Yes | Yes, from a snapshot file | From its cache file; new entries are fetched |
| An entry missing from the saved state | Reads as absent | Error | Absent in a self-contained snapshot; read from the network in a partial export | Fetched from the network |
| Can start from a past ledger | Yes, from history archives | No, it captures the current one | Yes, with `--fork-mode checkpoint` | No, only the reported number changes |
| Signatures | Not checked with mocked authorization | Not checked with mocked authorization | Checked | Not checked by the server |
| Transaction fees | No | No | Yes | Resource fee estimate from the server |
| Expired persistent entries | Not covered in the guide | Stay readable; archival is not modelled | Restored when a contract call marks them; separate restore operations are not modelled | Not modelled |
| Local RPC server | No | No | Yes | Yes |
| Soroban version | That of your SDK | One release line each for protocols 27 to 30 | Protocols 29 and 30 | `soroban-sdk` 25.x |
| Call tree | No | No | Step report and debugger in the browser demo | Yes |

The checked versions are Kanatoko 30.1.2, the
[Soroban Sim documentation at `ea875c3`](https://github.com/theahaco/soroban-sim/tree/ea875c337e31e1da997e9d58716432eb1b44022f)
and the
[soroban-fork README at `4c42410`](https://github.com/lobotomoe/soroban-fork/blob/4c42410df21711fb49d7b936e0017b35b3d933f0/README.md).
"Reads as absent" for the SDK comes from the source of `soroban-ledger-snapshot`
30.0.0. Soroban Sim's Vitest and
browser packages were not on npm at that commit. The tools were not benchmarked against each other.

## What Kanatoko does not show

A passing Kanatoko test shows how contracts behave in the Soroban Host on the
captured state. It does not show that a transaction would be accepted: envelopes,
signatures, fees and consensus are outside the test. Nor does it test the
restoring of archived entries. See
[Evidence boundary](../README.md#evidence-boundary).
