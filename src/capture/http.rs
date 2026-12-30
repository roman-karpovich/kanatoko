//! The JSON-RPC transport of online captures.
use std::{rc::Rc, thread, time::Duration};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{de::DeserializeOwned, Deserialize};
use sha2::{Digest, Sha256};
use soroban_env_host::xdr::{
    LedgerEntry, LedgerEntryData, LedgerEntryExt, LedgerHeader, LedgerKey, Limits, ReadXdr,
    WriteXdr,
};

use super::{
    hex, Anchor, EntryBatch, FetchedEntry, Network, RequestRateLimiter, Transport, TransportFailure,
};

const RPC_RETRY_BACKOFF: [Duration; 3] = [
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
];
const RPC_MAX_RETRY_AFTER: Duration = Duration::from_secs(5);

pub(super) struct HttpTransport {
    rpc_url: String,
    agent: ureq::Agent,
    rate_limiter: Rc<RequestRateLimiter>,
}

impl HttpTransport {
    pub(super) fn new(rpc_url: String, rate_limiter: Rc<RequestRateLimiter>) -> Self {
        Self {
            rpc_url,
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(30))
                .build(),
            rate_limiter,
        }
    }

    fn rpc<T: DeserializeOwned>(
        &self,
        operation: &'static str,
        params: &serde_json::Value,
    ) -> Result<T, TransportFailure> {
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": operation,
            "params": params,
        });
        let response = send_read_rpc_with_retry(
            || {
                self.rate_limiter.wait();
                self.agent.post(&self.rpc_url).send_json(request.clone())
            },
            thread::sleep,
        )
        .map_err(|_| TransportFailure::rpc(operation))?;
        let body: RpcResponse<T> = response
            .into_json()
            .map_err(|_| TransportFailure::rpc(operation))?;
        if body.error.is_some() {
            return Err(TransportFailure::rpc(operation));
        }
        body.result.ok_or(TransportFailure::rpc(operation))
    }
}

// All RPC methods routed through this helper are read-only. Keep transaction
// submission out of this retry path.
pub(super) fn send_read_rpc_with_retry(
    mut send: impl FnMut() -> Result<ureq::Response, ureq::Error>,
    mut sleep: impl FnMut(Duration),
) -> Result<ureq::Response, Box<ureq::Error>> {
    let mut retry = 0_usize;
    loop {
        match send() {
            Err(ureq::Error::Status(status, response))
                if is_retryable_http_status(status) && retry < RPC_RETRY_BACKOFF.len() =>
            {
                let Some(delay) =
                    retry_delay(RPC_RETRY_BACKOFF[retry], response.header("Retry-After"))
                else {
                    return Err(Box::new(ureq::Error::Status(status, response)));
                };
                retry += 1;
                sleep(delay);
            }
            result => return result.map_err(Box::new),
        }
    }
}

const fn is_retryable_http_status(status: u16) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504)
}

fn retry_delay(backoff: Duration, retry_after: Option<&str>) -> Option<Duration> {
    let Some(retry_after) = retry_after else {
        return Some(backoff);
    };
    let Ok(seconds) = retry_after.trim().parse::<u64>() else {
        return Some(backoff);
    };
    let retry_after = Duration::from_secs(seconds);
    // Do not violate a long server-requested pause by retrying early.
    if retry_after > RPC_MAX_RETRY_AFTER {
        return None;
    }
    Some(backoff.max(retry_after))
}

impl Transport for HttpTransport {
    fn network(&self) -> Result<Network, TransportFailure> {
        let wire: NetworkWire = self.rpc("getNetwork", &serde_json::json!({}))?;
        Ok(Network {
            passphrase: wire.passphrase,
            protocol_version: wire.protocol_version,
        })
    }

    fn latest_ledger(&self) -> Result<Anchor, TransportFailure> {
        let wire: LatestWire = self.rpc(LATEST_LEDGER_OPERATION, &serde_json::json!({}))?;
        decode_latest_ledger(wire)
    }

    fn ledger_entries(&self, keys: &[LedgerKey]) -> Result<EntryBatch, TransportFailure> {
        let operation = "getLedgerEntries";
        let encoded: Result<Vec<String>, _> = keys
            .iter()
            .map(|key| key.to_xdr(Limits::none()).map(|xdr| BASE64.encode(xdr)))
            .collect();
        let encoded = encoded.map_err(|_| TransportFailure::rpc(operation))?;
        let wire: EntriesWire = self.rpc(operation, &serde_json::json!({ "keys": encoded }))?;
        let entries = wire
            .entries
            .unwrap_or_default()
            .into_iter()
            .map(|entry| decode_wire_entry(entry, operation))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(EntryBatch {
            latest_ledger: wire.latest_ledger,
            entries,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NetworkWire {
    passphrase: String,
    protocol_version: u32,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LatestWire {
    pub(super) id: String,
    pub(super) protocol_version: u32,
    pub(super) sequence: u32,
    pub(super) close_time: String,
    pub(super) header_xdr: String,
}

const LATEST_LEDGER_OPERATION: &str = "getLatestLedger";

/// Decodes and cross-checks a `getLatestLedger` answer.
///
/// A header that does not decode carries the answer's `protocolVersion`, so
/// [`transport_error`] can report a protocol whose header format this release
/// does not know as unsupported instead of as a transport failure.
pub(super) fn decode_latest_ledger(wire: LatestWire) -> Result<Anchor, TransportFailure> {
    let operation = LATEST_LEDGER_OPERATION;
    let bytes = BASE64
        .decode(&wire.header_xdr)
        .map_err(|_| TransportFailure::rpc(operation))?;
    let header = LedgerHeader::from_xdr(bytes.clone(), Limits::none())
        .map_err(|_| TransportFailure::undecodable_xdr(operation, Some(wire.protocol_version)))?;
    let timestamp = wire
        .close_time
        .parse::<u64>()
        .map_err(|_| TransportFailure::rpc(operation))?;
    if header.ledger_seq != wire.sequence
        || header.scp_value.close_time.0 != timestamp
        || hex(Sha256::digest(bytes)) != wire.id
    {
        return Err(TransportFailure::rpc(operation));
    }
    Ok(Anchor {
        sequence: wire.sequence,
        hash: wire.id,
        protocol_version: wire.protocol_version,
        timestamp,
        base_reserve: header.base_reserve,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EntriesWire {
    entries: Option<Vec<EntryWire>>,
    latest_ledger: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EntryWire {
    pub(super) key: String,
    pub(super) xdr: String,
    pub(super) last_modified_ledger_seq: u32,
    pub(super) live_until_ledger_seq: Option<u32>,
    pub(super) ext_xdr: Option<String>,
}

#[derive(Deserialize)]
struct RpcResponse<T> {
    result: Option<T>,
    error: Option<serde_json::Value>,
}

/// Decodes one `getLedgerEntries` entry.
///
/// The answer reports no ledger protocol, so XDR that does not decode is
/// marked without one; the caller supplies the protocol of the ledger read.
pub(super) fn decode_wire_entry(
    wire: EntryWire,
    operation: &'static str,
) -> Result<FetchedEntry, TransportFailure> {
    let undecodable = |_| TransportFailure::undecodable_xdr(operation, None);
    let key_bytes = BASE64
        .decode(wire.key)
        .map_err(|_| TransportFailure::rpc(operation))?;
    let key = LedgerKey::from_xdr(key_bytes, Limits::none()).map_err(undecodable)?;
    let entry_bytes = BASE64
        .decode(wire.xdr)
        .map_err(|_| TransportFailure::rpc(operation))?;
    let data = LedgerEntryData::from_xdr(entry_bytes, Limits::none()).map_err(undecodable)?;
    let ext = wire
        .ext_xdr
        .ok_or(TransportFailure::rpc(operation))
        .and_then(|encoded| {
            BASE64
                .decode(encoded)
                .map_err(|_| TransportFailure::rpc(operation))
        })
        .and_then(|bytes| LedgerEntryExt::from_xdr(bytes, Limits::none()).map_err(undecodable))?;
    let entry = LedgerEntry {
        last_modified_ledger_seq: wire.last_modified_ledger_seq,
        data,
        ext,
    };
    if entry.to_key() != key {
        return Err(TransportFailure::rpc(operation));
    }
    Ok(FetchedEntry {
        entry: Rc::new(entry),
        live_until: wire.live_until_ledger_seq,
    })
}
