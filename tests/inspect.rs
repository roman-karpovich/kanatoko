//! Listing the readable text of a fixture before it is published.
#![cfg(all(feature = "capture", kanatoko_protocol_30_fixtures))]

use std::{fs, path::PathBuf, process::Command};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use kanatoko::{inspect_fixture, CapturedFixture, EntryText, TextKind};
use serde_json::{json, Value};
use soroban_env_host::xdr::{
    ContractDataDurability, ContractDataEntry, ContractExecutable, ContractId, ExtensionPoint,
    Hash, LedgerEntry, LedgerEntryData, LedgerEntryExt, LedgerKey, LedgerKeyContractData, Limits,
    ScAddress, ScBytes, ScContractInstance, ScMap, ScMapEntry, ScString, ScSymbol, ScVal, WriteXdr,
};

const TESTNET_BUNDLE: &str = "fixtures/testnet/native-xlm-p30/auto-capture.json";
const TESTNET_PASSPHRASE: &str = "Test SDF Network ; September 2015";

fn symbol(value: &str) -> ScVal {
    ScVal::Symbol(ScSymbol(value.try_into().unwrap()))
}

fn string(value: &str) -> ScVal {
    ScVal::String(ScString(value.try_into().unwrap()))
}

fn bytes(value: &[u8]) -> ScVal {
    ScVal::Bytes(ScBytes(value.to_vec().try_into().unwrap()))
}

fn tuple<const N: usize>(values: [ScVal; N]) -> ScVal {
    ScVal::Vec(Some(Vec::from(values).try_into().unwrap()))
}

fn map(entries: Vec<(ScVal, ScVal)>) -> ScMap {
    ScMap(
        entries
            .into_iter()
            .map(|(key, val)| ScMapEntry { key, val })
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
    )
}

fn contract(id: u8) -> ScAddress {
    ScAddress::Contract(ContractId(Hash([id; 32])))
}

fn data(contract: ScAddress, key: ScVal, val: ScVal) -> Value {
    let entry = LedgerEntry {
        last_modified_ledger_seq: 1,
        data: LedgerEntryData::ContractData(ContractDataEntry {
            ext: ExtensionPoint::V0,
            contract,
            key,
            durability: ContractDataDurability::Persistent,
            val,
        }),
        ext: LedgerEntryExt::V0,
    };
    json!({ "entry": entry, "live_until": 100 })
}

/// Writes a bundle whose people and values are all invented. Its digests are
/// not valid: inspection has to work on a file that no longer verifies.
fn invented_registry(label: &str) -> PathBuf {
    let absent = LedgerKey::ContractData(LedgerKeyContractData {
        contract: contract(1),
        key: tuple([symbol("Handle"), string("example-absent")]),
        durability: ContractDataDurability::Persistent,
    });
    let mut bundle: Value = serde_json::from_slice(&fs::read(TESTNET_BUNDLE).unwrap()).unwrap();
    bundle["ledger_snapshot"]["ledger_entries"] = json!([
        data(
            contract(1),
            tuple([symbol("Member"), ScVal::U32(7)]),
            ScVal::Map(Some(map(vec![
                (symbol("active"), ScVal::Bool(true)),
                (symbol("email_hash"), bytes(&[0xab; 32])),
                (symbol("handle"), string("example-handle")),
                (symbol("site"), bytes(b"https://example.com")),
            ]))),
        ),
        data(contract(1), symbol("Count"), ScVal::U32(1)),
        data(
            contract(2),
            ScVal::LedgerKeyContractInstance,
            ScVal::ContractInstance(ScContractInstance {
                executable: ContractExecutable::StellarAsset,
                storage: Some(map(vec![
                    (symbol("Name"), tuple([string("Example\u{1b}[2J")])),
                    (tuple([symbol("Admin")]), ScVal::U32(1)),
                    (
                        tuple([symbol("Nick"), string("example-nick")]),
                        ScVal::U32(2),
                    ),
                ])),
            }),
        ),
    ]);
    bundle["known_absent"] = json!([BASE64.encode(absent.to_xdr(Limits::none()).unwrap())]);
    let path = std::env::temp_dir().join(format!(
        "kanatoko-inspect-{label}-{}.json",
        std::process::id()
    ));
    fs::write(&path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    path
}

fn text(entry: &EntryText) -> Vec<(&str, TextKind, &str)> {
    entry
        .text
        .iter()
        .map(|item| (item.path.as_str(), item.kind, item.value.as_str()))
        .collect()
}

#[test]
fn lists_text_by_contract_and_entry() {
    let path = invented_registry("api");
    let entries = inspect_fixture(&path).unwrap();
    fs::remove_file(path).unwrap();

    let labels: Vec<_> = entries
        .iter()
        .map(|entry| (entry.owner.clone(), entry.key.as_str(), entry.present))
        .collect();
    let (first, second) = (contract(1).to_string(), contract(2).to_string());
    assert_eq!(
        labels,
        [
            (first.clone(), "Count", true),
            (first.clone(), "Handle(\"example-absent\")", false),
            (first, "Member(7)", true),
            (second, "instance", true),
        ]
    );
    assert_eq!(text(&entries[0]), [("key", TextKind::Symbol, "Count")]);
    assert_eq!(
        text(&entries[1]),
        [
            ("key[0]", TextKind::Symbol, "Handle"),
            ("key[1]", TextKind::String, "example-absent"),
        ]
    );
    let hash = format!("0x{}", "ab".repeat(32));
    assert_eq!(
        text(&entries[2]),
        [
            ("key[0]", TextKind::Symbol, "Member"),
            // The value holds no text, so the field name is listed itself.
            ("value", TextKind::Symbol, "active"),
            ("value.email_hash", TextKind::Bytes, hash.as_str()),
            ("value.handle", TextKind::String, "example-handle"),
            ("value.site", TextKind::Bytes, "https://example.com"),
        ]
    );
    assert_eq!(
        text(&entries[3]),
        [
            ("storage.Name[0]", TextKind::String, "Example\u{1b}[2J"),
            ("storage", TextKind::Symbol, "Admin"),
            ("storage.key[0]", TextKind::Symbol, "Nick"),
            ("storage.key[1]", TextKind::String, "example-nick"),
        ]
    );
}

#[test]
fn a_loaded_fixture_lists_the_same_text_as_its_file() {
    let fixture = CapturedFixture::from_file(TESTNET_BUNDLE, TESTNET_PASSPHRASE).unwrap();
    let entries = fixture.readable_text();

    assert_eq!(entries, inspect_fixture(TESTNET_BUNDLE).unwrap());
    assert!(entries
        .iter()
        .flat_map(|entry| &entry.text)
        .any(|item| item.value == "native"));
}

/// The network and protocol do not matter for reading text.
#[test]
fn inspects_fixtures_of_other_networks_and_protocols() {
    for bundle in [
        "fixtures/mainnet/soroswap-xlm-usdc/capture.json",
        "fixtures/mainnet/soroswap-xlm-usdc/capture-p29.json",
        "fixtures/standalone/native-xlm-stateful-p30/capture.json",
    ] {
        assert!(!inspect_fixture(bundle).unwrap().is_empty(), "{bundle}");
    }
    assert!(inspect_fixture("Cargo.toml").is_err());
    assert!(inspect_fixture("fixtures/no-such-file.json").is_err());
}

#[test]
fn cli_prints_escaped_text_grouped_by_contract() {
    let path = invented_registry("cli");
    let output = Command::new(env!("CARGO_BIN_EXE_kanatoko"))
        .arg("inspect")
        .arg(&path)
        .output()
        .unwrap();
    fs::remove_file(path).unwrap();

    assert!(output.status.success());
    let hash = "ab".repeat(32);
    let expected = format!(
        "{}\n  Count\n  Handle(\"example-absent\") (absent)\n  Member(7)\n    \
         value: active\n    value.email_hash: 0x{hash}\n    \
         value.handle: \"example-handle\"\n    value.site: \"https://example.com\"\n\n\
         {}\n  instance\n    storage.Name[0]: \"Example\\u{{1b}}[2J\"\n    \
         storage: Admin\n    storage.key[0]: Nick\n    storage.key[1]: \"example-nick\"\n",
        contract(1),
        contract(2),
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn cli_inspect_needs_exactly_one_file() {
    for args in [&["inspect"][..], &["inspect", "a.json", "b.json"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_kanatoko"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8(output.stderr)
            .unwrap()
            .contains("kanatoko inspect FILE"));
    }
}
