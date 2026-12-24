//! Effective and recorded time over trusted, append-only Item versions.
use fjell_schema::{Domain, Invalid, identity, item, key, snapshot};
use serde_json::{Value as V, json};
use std::collections::{BTreeSet, BinaryHeap, HashMap};
use time::{PrimitiveDateTime, macros::format_description};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Event,
    Clock,
    Interval,
    Order,
    Ambiguous,
    Scope,
    Schema(Invalid),
}
impl From<Invalid> for Error {
    fn from(e: Invalid) -> Self {
        Self::Schema(e)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Self::Schema(e) = self {
            f.write_str(e.code)
        } else {
            f.write_str(&format!("{self:?}").to_uppercase())
        }
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
fn check(ok: bool, e: Error) -> Result<()> {
    if ok { Ok(()) } else { Err(e) }
}
fn stamp(t: &str) -> Result<()> {
    let fmt =
        format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");
    check(
        t.len() == 24
            && !t.starts_with("0000")
            && t.as_bytes()[0].is_ascii_digit()
            && PrimitiveDateTime::parse(t, fmt).is_ok(),
        Error::Clock,
    )
}
fn time(t: &V) -> Result<&str> {
    t.as_str().ok_or(Error::Clock)
}
fn event(d: &Domain, x: &V) -> Result<V> {
    check(
        x.as_object().is_some_and(|o| {
            o.len() == 4
                && ["record", "effective", "until", "recorded"]
                    .iter()
                    .all(|k| o.contains_key(*k))
        }),
        Error::Event,
    )?;
    let effective = time(&x["effective"])?;
    let recorded = time(&x["recorded"])?;
    stamp(effective)?;
    stamp(recorded)?;
    if !x["until"].is_null() {
        let end = time(&x["until"])?;
        stamp(end)?;
        check(effective < end, Error::Interval)?;
    }
    let row = item(d, &x["record"])?;
    let e = &row["events"];
    check(
        time(&e["created"]["at"])? <= time(&e["updated"]["at"])?
            && time(&e["updated"]["at"])? <= recorded
            && (e["deleted"]["at"].is_null() || e["deleted"]["at"] == effective),
        Error::Clock,
    )?;
    Ok(json!({"record":row,"effective":effective,"until":x["until"],"recorded":recorded}))
}
fn overlap(a: &V, b: &V) -> Result<bool> {
    Ok(
        (a["until"].is_null() || time(&b["effective"])? < time(&a["until"])?)
            && (b["until"].is_null() || time(&a["effective"])? < time(&b["until"])?),
    )
}
// Sort only the temporary index at a recording instant, never its delivery log.
fn finish(groups: &mut HashMap<String, Vec<&V>>) -> Result<()> {
    for group in groups.values_mut() {
        group.sort_unstable_by(|a, b| a["effective"].as_str().cmp(&b["effective"].as_str()));
        for pair in group.windows(2) {
            check(!overlap(pair[0], pair[1])?, Error::Ambiguous)?;
        }
    }
    groups.clear();
    Ok(())
}
fn events(raw: &V) -> Result<&Vec<V>> {
    raw.as_array().ok_or(Error::Event)
}
/// Intervals include the start and exclude the end. Recording order is monotonic.
pub fn history(d: &Domain, scope: &str, raw: &V) -> Result<V> {
    check(
        (1..=128).contains(&scope.len())
            && scope
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:/-".contains(&b)),
        Error::Scope,
    )?;
    let mut at_time: HashMap<String, Vec<&V>> = HashMap::new();
    let mut last = "";
    let mut normalized = vec![];
    for c in events(raw)? {
        normalized.push(event(d, c)?);
        let known = time(&c["recorded"])?;
        check(last <= known, Error::Order)?;
        if last != known {
            finish(&mut at_time)?;
        }
        let group = at_time.entry(identity(&c["record"]["key"])?).or_default();
        group.push(c);
        last = known;
    }
    finish(&mut at_time)?;
    Ok(
        json!({"format":"fjell.history/1","scope":scope,"domain":d.as_value()["name"],"version":d.as_value()["version"],"events":normalized}),
    )
}
fn checked(d: &Domain, h: &V, scope: &str) -> Result<V> {
    check(
        h.as_object().is_some_and(|o| o.len() == 5)
            && h["format"] == "fjell.history/1"
            && h["scope"] == scope
            && h["domain"] == d.as_value()["name"]
            && h["version"].as_f64() == d.as_value()["version"].as_f64(),
        Error::Scope,
    )?;
    history(d, scope, &h["events"])
}
pub fn append(d: &Domain, h: &V, scope: &str, c: &V) -> Result<V> {
    let mut checked = checked(d, h, scope)?;
    let normalized = event(d, c)?;
    let rows = checked["events"].as_array_mut().ok_or(Error::Event)?;
    if rows.contains(&normalized) {
        return Ok(checked);
    }
    rows.push(normalized);
    history(d, scope, &checked["events"])
}
fn active(c: &V, t: &str) -> bool {
    c["effective"].as_str().is_some_and(|s| s <= t) && c["until"].as_str().is_none_or(|s| t < s)
}
fn select<'a>(d: &Domain, h: &'a V, k: &V, known_at: &str) -> Result<Vec<&'a V>> {
    stamp(known_at)?;
    let token = identity(&key(d, k)?)?;
    let mut rows = vec![];
    for e in events(&h["events"])? {
        if time(&e["recorded"])? <= known_at && identity(&e["record"]["key"])? == token {
            rows.push(e);
        }
    }
    Ok(rows)
}
fn winner<'a>(rows: &[&'a V], t: &str) -> Option<&'a V> {
    rows.iter().rev().copied().find(|c| active(c, t))
}
fn live(c: Option<&V>) -> V {
    c.filter(|e| e["record"]["events"]["deleted"]["at"].is_null())
        .map(|e| e["record"].clone())
        .unwrap_or(V::Null)
}
pub fn as_of(d: &Domain, h: &V, scope: &str, k: &V, effective: &str, known_at: &str) -> Result<V> {
    stamp(effective)?;
    let h = checked(d, h, scope)?;
    let rows = select(d, &h, k, known_at)?;
    Ok(live(winner(&rows, effective)))
}
/// Require all parents and refs to be resolvable at these two clocks.
pub fn snapshot_at(
    d: &Domain,
    h: &V,
    scope: &str,
    effective: &str,
    known_at: &str,
) -> Result<Vec<V>> {
    stamp(effective)?;
    stamp(known_at)?;
    let h = checked(d, h, scope)?;
    let mut map = HashMap::new();
    for (i, e) in events(&h["events"])?.iter().enumerate() {
        if time(&e["recorded"])? > known_at || !active(e, effective) {
            continue;
        }
        let row = &e["record"];
        let token = identity(&row["key"])?;
        if row["events"]["deleted"]["at"].is_null() {
            map.entry(token).or_insert((i, row)).1 = row;
        } else {
            map.remove(&token);
        }
    }
    let mut rows = map.into_values().collect::<Vec<_>>();
    rows.sort_by_key(|r| r.0);
    Ok(snapshot(
        d,
        &V::Array(rows.into_iter().map(|(_, r)| r.clone()).collect()),
    )?)
}
/// Distinguish missing intervals from deletions without exposing a deleted record.
pub fn timeline(
    d: &Domain,
    h: &V,
    scope: &str,
    k: &V,
    from: &str,
    until: &str,
    known_at: &str,
) -> Result<Vec<V>> {
    stamp(from)?;
    stamp(until)?;
    check(from < until, Error::Interval)?;
    let h = checked(d, h, scope)?;
    let rows = select(d, &h, k, known_at)?;
    let mut points = BTreeSet::from([from, until]);
    for c in &rows {
        for t in [&c["effective"], &c["until"]] {
            if let Some(p) = t.as_str()
                && p > from
                && p < until
            {
                points.insert(p);
            }
        }
    }
    let points = points.into_iter().collect::<Vec<_>>();
    let mut out: Vec<V> = vec![];
    let mut last = None;
    // Process each effective boundary once. Heap indices encode recording order.
    let mut upcoming = (0..rows.len()).collect::<Vec<_>>();
    upcoming.sort_unstable_by(|&a, &b| {
        rows[b]["effective"]
            .as_str()
            .cmp(&rows[a]["effective"].as_str())
    });
    let mut active_indices = BinaryHeap::new();
    for pair in points.windows(2) {
        while let Some(&i) = upcoming.last()
            && time(&rows[i]["effective"])? <= pair[0]
        {
            upcoming.pop();
            active_indices.push(i);
        }
        while let Some(&i) = active_indices.peek()
            && !active(rows[i], pair[0])
        {
            active_indices.pop();
        }
        let c = active_indices.peek().map(|&i| rows[i]);
        if let Some(prev) = out.last_mut()
            && last == c
        {
            prev["until"] = json!(pair[1]);
            continue;
        }
        let record = live(c);
        let status = if !record.is_null() {
            "live"
        } else if c.is_some() {
            "deleted"
        } else {
            "missing"
        };
        out.push(json!({"from":pair[0],"until":pair[1],"status":status,"recorded":c.map(|e|&e["recorded"]),"record":record}));
        last = c;
    }
    Ok(out)
}
