//! Stands in for the HTTP transport when the `capture` feature is off, so that
//! a replay-only build has the same API without an HTTP and TLS stack.
use std::rc::Rc;

use soroban_env_host::xdr::LedgerKey;

use super::{Anchor, EntryBatch, Network, RequestRateLimiter, Transport, TransportFailure};

const UNAVAILABLE: TransportFailure = TransportFailure::rpc(
    "an online run: Kanatoko was built without its `capture` feature. Enable it, or replay a \
     saved fixture with `.offline()`",
);

pub(super) struct HttpTransport;

impl HttpTransport {
    pub(super) fn new(_rpc_url: String, _rate_limiter: Rc<RequestRateLimiter>) -> Self {
        Self
    }
}

impl Transport for HttpTransport {
    fn network(&self) -> Result<Network, TransportFailure> {
        Err(UNAVAILABLE)
    }

    fn latest_ledger(&self) -> Result<Anchor, TransportFailure> {
        Err(UNAVAILABLE)
    }

    fn ledger_entries(&self, _keys: &[LedgerKey]) -> Result<EntryBatch, TransportFailure> {
        Err(UNAVAILABLE)
    }
}
