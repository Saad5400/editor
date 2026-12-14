//! `save`: what a page that held the lease sequenced, replayed by the application over its saved
//! document with the seats it knows (ADR 0082). A filter, not a verdict: a transaction whose writer may
//! not write keeps its place in the log and changes nothing; the rest are kept.
//!
//! Input: `{"snapshot": base64, "seq": n, "term": t, "repair_next": n, "acked": {actor: txn},
//! "seats": {actor: seat}, "txns": [base64], "hash": hex?, "rebase": bool?}`. The transactions are
//! the host's commits after `seq`, in order. With `rebase` they are one writer's, made away from any
//! host: each is put on the saved document as it stands, and one saved before is passed over.
//!
//! Answer: `{"snapshot", "seq", "repair_next", "acked", "refused": [seq], "stale": [index],
//! "state_hash": hex, "same": bool}`, with what is wanted besides. `same` says the state is the one
//! the host said it had (`hash`) and every transaction took the place the host gave it.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::base::ActorId;
use ed_api::model::{CommitBody, Document, Op, Policy, Txn};
use ed_api::{CommitRepair, Registry};
use ed_bind_server::pass::{base64, unbase64_usual};
use ed_sync::{Host, SubmitError};
use serde_json::{Map, Value, json};

use crate::profile::Profile;
use crate::verbs::Failure;

/// Each actor does what its seat lets it; an actor with no seat, nothing.
struct Seated(BTreeMap<ActorId, Arc<dyn Policy>>);

impl Policy for Seated {
    fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool {
        self.0.get(&actor).is_some_and(|policy| policy.allows(actor, op, state))
    }
}

fn refused(why: &str) -> Failure {
    Failure::Refused(why.to_owned())
}

fn by_actor(said: &Value, name: &str) -> Result<BTreeMap<ActorId, Value>, Failure> {
    let Some(map) = said.get(name).filter(|value| !value.is_null()) else {
        return Ok(BTreeMap::new());
    };
    let map = map.as_object().ok_or_else(|| refused(&format!("`{name}` is an object by actor")))?;
    map.iter()
        .map(|(actor, value)| {
            let actor =
                actor.parse().map_err(|_| refused(&format!("`{name}` is keyed by actors' numbers")))?;
            Ok((ActorId::new(actor), value.clone()))
        })
        .collect()
}

/// The host made again from the request, and what it is to replay.
pub(crate) fn replay(
    profile: &dyn Profile,
    registry: &Arc<Registry>,
    input: &[u8],
) -> Result<(Host, Map<String, Value>), Failure> {
    let said: Value = serde_json::from_slice(input).map_err(|_| refused("a request that is no JSON"))?;
    let number = |name: &str| {
        said.get(name).and_then(Value::as_u64).ok_or_else(|| refused(&format!("`{name}` is a whole number")))
    };
    let snapshot = said
        .get("snapshot")
        .and_then(Value::as_str)
        .and_then(unbase64_usual)
        .ok_or_else(|| refused("a snapshot is sent in base64 under `snapshot`"))?;
    let (seq, term) = (number("seq")?, number("term")?);
    let repair_next = said.get("repair_next").and_then(Value::as_u64).unwrap_or(1);
    let acked = by_actor(&said, "acked")?
        .into_iter()
        .map(|(actor, txn)| {
            txn.as_u64().map(|txn| (actor, txn)).ok_or_else(|| refused("`acked` holds whole numbers"))
        })
        .collect::<Result<_, _>>()?;
    let seats = by_actor(&said, "seats")?
        .into_iter()
        .filter_map(|(actor, seat)| Some((actor, profile.seat(seat.as_str()?)?)))
        .collect();
    let txns: Vec<Txn> = said
        .get("txns")
        .and_then(Value::as_array)
        .ok_or_else(|| refused("the transactions are a list under `txns`"))?
        .iter()
        .map(|txn| txn.as_str().and_then(unbase64_usual).and_then(|bytes| Txn::decode(&bytes).ok()))
        .collect::<Option<_>>()
        .ok_or_else(|| refused("a transaction that cannot be read"))?;
    let repair = Arc::new(CommitRepair(Arc::clone(registry)));
    let mut host = Host::resume(&snapshot, seq, term, repair_next, acked, Arc::new(Seated(seats)), repair)
        .map_err(|_| refused("not a document as an editor writes it out"))?;
    host.state().check().map_err(|_| refused("not a document as an editor writes it out"))?;
    let rebase = said.get("rebase").and_then(Value::as_bool).unwrap_or(false);
    let (mut gone, mut stale, mut misplaced) = (Vec::new(), Vec::new(), false);
    for (index, txn) in txns.iter().enumerate() {
        let expected = host.seq().saturating_add(1);
        match host.submit(txn) {
            Ok(commit) => {
                misplaced |= commit.seq != expected;
                if matches!(commit.body, CommitBody::Refused { .. }) {
                    gone.push(commit.seq);
                }
            }
            Err(SubmitError::Stale) => stale.push(index),
            Err(SubmitError::Store(why)) => return Err(Failure::Failed(why.to_string())),
        }
    }
    let hash = format!("{:032x}", host.state().state_hash());
    let told = said.get("hash").and_then(Value::as_str);
    let same = !rebase && told == Some(hash.as_str()) && stale.is_empty() && !misplaced;
    let acked: Map<String, Value> =
        host.acked().into_iter().map(|(actor, txn)| (actor.get().to_string(), json!(txn))).collect();
    let mut answer = Map::new();
    answer.insert("snapshot".to_owned(), Value::String(base64(&host.state().snapshot())));
    answer.insert("seq".to_owned(), json!(host.seq()));
    answer.insert("repair_next".to_owned(), json!(host.repair_next()));
    answer.insert("acked".to_owned(), Value::Object(acked));
    answer.insert("refused".to_owned(), json!(gone));
    answer.insert("stale".to_owned(), json!(stale));
    answer.insert("state_hash".to_owned(), Value::String(hash));
    answer.insert("same".to_owned(), Value::Bool(same));
    Ok((host, answer))
}
