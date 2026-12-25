//! Lists the readable text of a fixture, for review before it is published.

use std::{fmt::Write as _, fs, path::Path};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Deserialize;
use soroban_env_host::xdr::{
    LedgerEntryData, LedgerKey, Limits, ReadXdr, ScAddress, ScMap, ScString, ScSymbol, ScVal,
};
use soroban_ledger_snapshot::LedgerSnapshot;

use crate::{CaptureError, CapturedFixture};

/// Text held by one ledger entry of a fixture.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct EntryText {
    /// Address of the contract or account that the entry belongs to.
    pub owner: String,
    /// The entry's key in a compact form, such as `Balance(G...)`, `instance`
    /// for contract instance storage, or `account`.
    pub key: String,
    /// `false` for a key that the scenario read and the network did not have.
    /// Its key can hold text too.
    pub present: bool,
    /// Everything readable in the key and the value.
    pub text: Vec<TextItem>,
}

/// One readable value and its place in the ledger entry.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct TextItem {
    /// Where the value is, such as `key[1]`, `value.name` or
    /// `storage.Config.name`.
    ///
    /// The name of a struct field or of a plain enum variant is part of the
    /// path of the text below it. It is an item of its own, at the path of the
    /// map, only if there is no such text. Text inside other map keys has
    /// `key` in its path, such as `storage.key[1]`.
    pub path: String,
    pub kind: TextKind,
    /// The text exactly as stored. It comes from the network, so escape it
    /// before printing it to a terminal. Invalid UTF-8 is replaced.
    pub value: String,
}

/// The contract type of a [`TextItem`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum TextKind {
    Symbol,
    String,
    /// Bytes: as text if they are printable UTF-8, otherwise as `0x` and
    /// hexadecimal digits. The latter include hashes, which can still identify
    /// a person.
    Bytes,
}

/// Lists the readable text in a capture bundle file.
///
/// A fixture for a public repository should not publish personal data such as
/// names, handles or email hashes. It cannot be redacted later, because its
/// digests cover every entry. Review this list before committing it.
///
/// The file is only read, not validated: any network, protocol and digest is
/// accepted. The list is sorted by owner and key. It covers strings, symbols
/// and bytes in contract data, and the home domain of accounts. It does not
/// cover addresses inside values, numbers, or contract WASM.
///
/// # Errors
///
/// Returns an error if the file cannot be read or is not a capture bundle.
pub fn inspect_fixture(path: impl AsRef<Path>) -> Result<Vec<EntryText>, CaptureError> {
    #[derive(Deserialize)]
    struct Contents {
        ledger_snapshot: LedgerSnapshot,
        known_absent: Vec<String>,
    }

    let bytes = fs::read(path).map_err(|source| CaptureError::CaptureBundleIo {
        operation: "read",
        source,
    })?;
    let contents: Contents =
        serde_json::from_slice(&bytes).map_err(|_| CaptureError::MalformedCaptureBundle)?;
    let absent = contents
        .known_absent
        .iter()
        .map(|encoded| {
            let xdr = BASE64
                .decode(encoded)
                .map_err(|_| CaptureError::MalformedCaptureBundle)?;
            LedgerKey::from_xdr(xdr, Limits::none())
                .map_err(|_| CaptureError::MalformedCaptureBundle)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(list_text(&contents.ledger_snapshot, &absent))
}

impl CapturedFixture {
    /// Lists the readable text in this fixture, as [`inspect_fixture`] does for
    /// a file.
    ///
    /// # Panics
    ///
    /// Never panics for a fixture that was captured or loaded: its keys are
    /// already validated.
    #[must_use]
    pub fn readable_text(&self) -> Vec<EntryText> {
        let absent: Vec<_> = self
            .known_absent_keys()
            .map(|xdr| {
                LedgerKey::from_xdr(xdr, Limits::none()).expect("a fixture has validated keys")
            })
            .collect();
        list_text(self.frozen_fixture().ledger_snapshot(), &absent)
    }
}

fn list_text(snapshot: &LedgerSnapshot, absent: &[LedgerKey]) -> Vec<EntryText> {
    let present = snapshot
        .ledger_entries
        .iter()
        .filter_map(|(_, (entry, _))| present_text(&entry.data));
    let mut entries: Vec<_> = present
        .chain(absent.iter().filter_map(absent_text))
        .filter(|entry| !entry.text.is_empty())
        .collect();
    entries.sort_by(|a, b| (&a.owner, &a.key).cmp(&(&b.owner, &b.key)));
    entries
}

fn present_text(data: &LedgerEntryData) -> Option<EntryText> {
    match data {
        LedgerEntryData::ContractData(data) => {
            let mut entry = contract_data_text(&data.contract, &data.key, true);
            if let ScVal::ContractInstance(instance) = &data.val {
                if let Some(storage) = &instance.storage {
                    collect_map(storage, "storage", &mut entry.text);
                }
            } else {
                collect(&data.val, "value", &mut entry.text);
            }
            Some(entry)
        }
        LedgerEntryData::Account(account) => {
            let mut text = Vec::new();
            if !account.home_domain.is_empty() {
                push(
                    &mut text,
                    "home_domain",
                    TextKind::String,
                    account.home_domain.to_utf8_string_lossy(),
                );
            }
            Some(EntryText {
                owner: ScAddress::Account(account.account_id.clone()).to_string(),
                key: "account".to_owned(),
                present: true,
                text,
            })
        }
        _ => None,
    }
}

fn absent_text(key: &LedgerKey) -> Option<EntryText> {
    let LedgerKey::ContractData(data) = key else {
        return None;
    };
    Some(contract_data_text(&data.contract, &data.key, false))
}

fn contract_data_text(contract: &ScAddress, key: &ScVal, present: bool) -> EntryText {
    let mut text = Vec::new();
    collect(key, "key", &mut text);
    EntryText {
        owner: contract.to_string(),
        key: label(key),
        present,
        text,
    }
}

fn push(items: &mut Vec<TextItem>, path: &str, kind: TextKind, value: String) {
    items.push(TextItem {
        path: path.to_owned(),
        kind,
        value,
    });
}

fn collect(value: &ScVal, path: &str, items: &mut Vec<TextItem>) {
    match value {
        ScVal::Symbol(ScSymbol(symbol)) => {
            push(items, path, TextKind::Symbol, symbol.to_utf8_string_lossy());
        }
        ScVal::String(ScString(string)) | ScVal::ExecutableTag(ScString(string)) => {
            push(items, path, TextKind::String, string.to_utf8_string_lossy());
        }
        ScVal::Bytes(bytes) => {
            let value = printable(bytes).map_or_else(|| hex(bytes), str::to_owned);
            push(items, path, TextKind::Bytes, value);
        }
        ScVal::Vec(Some(values)) => {
            for (index, value) in values.iter().enumerate() {
                collect(value, &format!("{path}[{index}]"), items);
            }
        }
        ScVal::Map(Some(map)) => collect_map(map, path, items),
        _ => {}
    }
}

fn collect_map(map: &ScMap, path: &str, items: &mut Vec<TextItem>) {
    for entry in map.iter() {
        let key = label(&entry.key);
        if let Some(name) = plain_name(&entry.key) {
            let before = items.len();
            collect(&entry.val, &format!("{path}.{key}"), items);
            if items.len() == before {
                push(items, path, TextKind::Symbol, name.0.to_utf8_string_lossy());
            }
        } else {
            collect(&entry.key, &format!("{path}.key"), items);
            collect(&entry.val, &format!("{path}[{key}]"), items);
        }
    }
}

/// The name of a struct field or of an enum variant without fields.
fn plain_name(key: &ScVal) -> Option<&ScSymbol> {
    match key {
        ScVal::Symbol(name) => Some(name),
        ScVal::Vec(Some(values)) => match values.as_slice() {
            [ScVal::Symbol(name)] => Some(name),
            _ => None,
        },
        _ => None,
    }
}

/// Renders a ledger key on one line. Strings are quoted and escaped.
fn label(value: &ScVal) -> String {
    match value {
        ScVal::Bool(value) => value.to_string(),
        ScVal::Void => "void".to_owned(),
        ScVal::U32(value) => value.to_string(),
        ScVal::I32(value) => value.to_string(),
        ScVal::U64(value) => value.to_string(),
        ScVal::I64(value) => value.to_string(),
        ScVal::Timepoint(value) => value.0.to_string(),
        ScVal::Duration(value) => value.0.to_string(),
        ScVal::U128(value) => value.to_string(),
        ScVal::I128(value) => value.to_string(),
        ScVal::U256(value) => value.to_string(),
        ScVal::I256(value) => value.to_string(),
        ScVal::Bytes(bytes) => {
            printable(bytes).map_or_else(|| hex(bytes), |text| format!("{text:?}"))
        }
        ScVal::String(ScString(string)) | ScVal::ExecutableTag(ScString(string)) => {
            format!("{:?}", string.to_utf8_string_lossy())
        }
        ScVal::Symbol(ScSymbol(symbol)) => symbol.to_utf8_string_lossy().escape_debug().to_string(),
        ScVal::Address(address) => address.to_string(),
        ScVal::Vec(Some(values)) => match values.split_first() {
            // A contract enum variant is stored as its name and its fields.
            Some((ScVal::Symbol(name), [])) => label(&ScVal::Symbol(name.clone())),
            Some((ScVal::Symbol(name), fields)) => {
                format!(
                    "{}({})",
                    label(&ScVal::Symbol(name.clone())),
                    labels(fields)
                )
            }
            _ => format!("[{}]", labels(values)),
        },
        ScVal::Map(Some(map)) => {
            let entries: Vec<_> = map
                .iter()
                .map(|entry| format!("{}: {}", label(&entry.key), label(&entry.val)))
                .collect();
            format!("{{{}}}", entries.join(", "))
        }
        ScVal::LedgerKeyContractInstance => "instance".to_owned(),
        // Neither a contract's storage key nor readable text.
        ScVal::Vec(None)
        | ScVal::Map(None)
        | ScVal::Error(_)
        | ScVal::ContractInstance(_)
        | ScVal::LedgerKeyNonce(_) => value.name().to_owned(),
    }
}

fn labels(values: &[ScVal]) -> String {
    values.iter().map(label).collect::<Vec<_>>().join(", ")
}

fn printable(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    let readable = |c: char| !c.is_control() || matches!(c, '\n' | '\r' | '\t');
    (!text.is_empty() && text.chars().all(readable)).then_some(text)
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::from("0x");
    for byte in bytes {
        write!(output, "{byte:02x}").expect("String writes are infallible");
    }
    output
}
