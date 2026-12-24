//! Readable explanations for scenario failures.
//!
//! [`crate::CaptureError`] is an exhaustive public enum, so it cannot gain
//! fields without breaking downstream matches. The details it cannot carry are
//! written to stderr right before the error is returned. `cargo test` shows
//! that output next to the failing test.

use std::{
    any::Any,
    backtrace::{Backtrace, BacktraceStatus},
    cell::RefCell,
    collections::BTreeSet,
    fmt::{self, Write as _},
    panic::{set_hook, take_hook, AssertUnwindSafe},
    sync::Once,
};

use soroban_env_host::{
    testutils::call_with_suppressed_panic_hook,
    xdr::{ContractDataDurability, LedgerKey, Limits, ReadXdr, ScVal},
};

const MAX_LISTED_KEYS: usize = 10;

thread_local! {
    /// `Some` while this thread runs a scenario whose panic output is hidden.
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Recorder {
    last_panic: Option<PanicSite>,
}

struct PanicSite {
    location: Option<String>,
    backtrace: Backtrace,
}

/// A contained scenario panic whose standard output was suppressed.
pub(crate) struct ScenarioPanic {
    message: String,
    site: Option<PanicSite>,
}

impl fmt::Display for ScenarioPanic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("kanatoko: the scenario panicked during capture")?;
        if let Some(location) = self.site.as_ref().and_then(|site| site.location.as_ref()) {
            write!(formatter, " at {location}")?;
        }
        write!(formatter, ":\n{}", self.message.trim_end())?;
        match self.site.as_ref().map(|site| &site.backtrace) {
            Some(backtrace) if backtrace.status() == BacktraceStatus::Captured => {
                write!(formatter, "\nstack backtrace:\n{backtrace}")
            }
            _ => formatter.write_str("\nnote: set RUST_BACKTRACE=1 to see the calls that led here"),
        }
    }
}

/// Runs a scenario with the standard panic output suppressed, keeping the
/// message and location of the panic that ends it.
pub(crate) fn catch_silenced_panic<R>(scenario: impl FnOnce() -> R) -> Result<R, ScenarioPanic> {
    install_recording_hook();
    let outer = RECORDER.replace(Some(Recorder::default()));
    let outcome = call_with_suppressed_panic_hook(AssertUnwindSafe(scenario));
    let recorder = RECORDER.replace(outer);
    outcome.map_err(|payload| ScenarioPanic {
        message: panic_message(payload.as_ref()),
        // Absent when the scenario installed its own panic hook.
        site: recorder.and_then(|recorder| recorder.last_panic),
    })
}

/// Adds a recorder in front of the current panic hook, once per process. It
/// only observes threads inside [`catch_silenced_panic`] and always forwards.
fn install_recording_hook() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        // The Host wraps the hook lazily on first use. Let it do so first, so
        // that its suppression does not hide panics from the recorder.
        let _ = call_with_suppressed_panic_hook(|| ());
        let next = take_hook();
        set_hook(Box::new(move |info| {
            RECORDER.with(|recorder| {
                if let Ok(mut recorder) = recorder.try_borrow_mut() {
                    if let Some(recorder) = recorder.as_mut() {
                        recorder.last_panic = Some(PanicSite {
                            location: info.location().map(ToString::to_string),
                            backtrace: Backtrace::capture(),
                        });
                    }
                }
            });
            next(info);
        }));
    });
}

/// Text of a panic payload.
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(ToString::to_string))
        .unwrap_or_else(|| "the panic payload is not text".to_string())
}

/// Explains which ledger entries a replay needed and how to add them.
pub(crate) fn missing_entries_report(ledger: u32, missing: &BTreeSet<Vec<u8>>) -> String {
    format!(
        "kanatoko: the fixture captured at ledger {ledger} does not contain {} ledger \
         {} that this scenario uses:{}\n\
         Host errors such as `Error(Storage, InternalError)` above are a consequence of this.\n\
         To add them, run the scenario once with network access: drop `.offline()` and keep the \
         same `.cache(path)`, or capture again with `CaptureBuilder`.",
        missing.len(),
        if missing.len() == 1 {
            "entry"
        } else {
            "entries"
        },
        describe_keys(missing),
    )
}

/// One line per canonical ledger key, bounded for large sets.
pub(crate) fn describe_keys<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> String {
    let mut keys = keys.into_iter();
    let mut text = String::new();
    for key in keys.by_ref().take(MAX_LISTED_KEYS) {
        let description = LedgerKey::from_xdr(key, Limits::none()).map_or_else(
            |_| "an undecodable ledger key".to_string(),
            |key| describe_key(&key),
        );
        let _ = write!(text, "\n  - {description}");
    }
    let rest = keys.count();
    if rest != 0 {
        let _ = write!(text, "\n  - and {rest} more");
    }
    text
}

fn describe_key(key: &LedgerKey) -> String {
    match key {
        LedgerKey::Account(account) => format!("account {}", account.account_id),
        LedgerKey::Trustline(line) => {
            format!("trustline of {} for {:?}", line.account_id, line.asset)
        }
        LedgerKey::ContractCode(code) => format!("contract WASM with hash {}", code.hash),
        LedgerKey::ContractData(data) if data.key == ScVal::LedgerKeyContractInstance => {
            format!("instance of contract {}", data.contract)
        }
        LedgerKey::ContractData(data) => format!(
            "{} storage of contract {}, key {}",
            match data.durability {
                ContractDataDurability::Persistent => "persistent",
                ContractDataDurability::Temporary => "temporary",
            },
            data.contract,
            describe_value(&data.key),
        ),
        other => format!("{other:?}"),
    }
}

fn describe_value(value: &ScVal) -> String {
    match value {
        ScVal::Symbol(symbol) => symbol.0.to_string(),
        ScVal::String(string) => format!("\"{}\"", string.0),
        ScVal::Address(address) => address.to_string(),
        ScVal::U32(number) => number.to_string(),
        ScVal::I32(number) => number.to_string(),
        ScVal::U64(number) => number.to_string(),
        ScVal::I64(number) => number.to_string(),
        ScVal::Vec(Some(values)) => {
            let values: Vec<String> = values.iter().map(describe_value).collect();
            format!("[{}]", values.join(", "))
        }
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use soroban_env_host::xdr::{
        ContractId, Hash, LedgerKeyContractData, ScAddress, ScSymbol, WriteXdr,
    };

    use super::*;

    fn storage_key(key: ScVal) -> Vec<u8> {
        LedgerKey::ContractData(LedgerKeyContractData {
            contract: ScAddress::Contract(ContractId(Hash([0; 32]))),
            key,
            durability: ContractDataDurability::Persistent,
        })
        .to_xdr(Limits::none())
        .unwrap()
    }

    #[test]
    fn silenced_panic_keeps_the_last_message_and_its_location() {
        let line = line!() + 3;
        let panic = catch_silenced_panic(|| {
            let _ = std::panic::catch_unwind(|| panic!("handled by the scenario"));
            panic!("reserve is {}", 7);
        })
        .unwrap_err()
        .to_string();

        assert!(panic.contains("reserve is 7"), "{panic}");
        assert!(panic.contains(&format!("{}:{line}:", file!())), "{panic}");
        assert!(!panic.contains("handled by the scenario"), "{panic}");
    }

    #[test]
    fn storage_keys_are_described_with_contract_durability_and_key() {
        let owner = ScVal::Address(ScAddress::Contract(ContractId(Hash([0; 32]))));
        let balance = ScVal::Symbol(ScSymbol("Balance".try_into().unwrap()));
        let key = storage_key(ScVal::Vec(Some(vec![balance, owner].try_into().unwrap())));
        let contract = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";

        assert_eq!(
            describe_keys([&key]),
            format!("\n  - persistent storage of contract {contract}, key [Balance, {contract}]")
        );
    }

    #[test]
    fn long_key_lists_are_bounded() {
        let keys: Vec<Vec<u8>> = (0..12).map(|id| storage_key(ScVal::U32(id))).collect();
        let text = describe_keys(&keys);

        assert_eq!(text.lines().count(), 1 + MAX_LISTED_KEYS + 1);
        assert!(text.ends_with("\n  - and 2 more"), "{text}");
    }
}
