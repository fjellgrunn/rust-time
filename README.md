[![Fjell Time · Rust. Ask what was known on a given date.](https://raw.githubusercontent.com/fjellgrunn/.github/852d51c72c2be6148576036a765d66b113c54f45/art/rust-time.jpg)](https://getfjell.com/time.html?language=rust)

[Field guide](https://getfjell.com/time.html?language=rust) · [Diagram](https://getfjell.com/diagrams.html?language=rust#flow-time) · [Connections](https://getfjell.com/architecture.html?language=rust#part-time) · [Playbook](https://github.com/fjellgrunn/rust-time/blob/5bf0231c92ef6163289b503f6c0c1421b7f4ccb4/docs/playbooks.md) · [For agents](https://getfjell.com/agents.html)

# Fjell Time · Rust

> Reproduce a historical answer. Keep the statement date fixed and advance the knowledge date across a correction.

Ask when a statement was true and when the application knew it. Keep
the original observation available after a late correction or scheduled
change. All three runtimes exercise the same [history](fixtures/history.json).

**Source release 0.1.0** · [Specification](https://github.com/fjellgrunn/specification) · [Conformance](https://github.com/fjellgrunn/conformance) · [Playbook](docs/playbooks.md) · [Agent guide](AGENTS.md) · [TypeScript](https://github.com/fjellgrunn/time) · [Python](https://github.com/fjellgrunn/python-time)

## Run locally

Rust 1.89+ with Cargo and a system linker. Git is required for pinned source dependencies. Run at the repository root.

```sh
cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings
cargo test --locked && cargo run --locked --example demo
```

```rust
use fjell_time::{history, as_of, snapshot_at};
let log = history(&d, scope, &events)?;
let row = as_of(&d, &log, scope, &key, effective, known_at)?;
let graph = snapshot_at(&d, &log, scope, effective, known_at)?;
```
[Run all eight point queries](examples/demo.rs).

## Two clocks

A debit of −1250 minor units was effective on November 2. A correction to
−1150 was recorded on November 5 and applies back to the second. A scheduled
price of −900 starts November 8. Query the same entry at different clocks.

| Effective date | Knowledge date | Amount in minor units |
| --- | --- | --- |
| November 4 | November 4 | −1250 |
| November 4 | November 6 | −1150 |
| November 8 | November 4 | −900 |
| November 10 | November 6 | Deleted |

The knowledge clock is inclusive. A version is eligible when its `recorded`
time is at or before that clock and the effective clock is inside
`[effective, until)`. Null `until` is open-ended. The latest eligible recording
wins. A correction with an end time expires at that exact instant. Earlier
versions can then become visible again. Use full UTC millisecond timestamps
and the complete typed key, including the original parent locations.

## Write and read rules

Each event contains exactly `record` (a **full** Item), `effective`, `until`
and `recorded`. Creation ≤ update ≤ recording. A tombstone's deletion time
equals the beginning of its effective interval. A scope selects one trusted
namespace. An authority supplies knowledge timestamps and orders appends.
Identical retries to `append` are idempotent. Reject out-of-order recordings
and overlapping facts for the same key at one recording time. Adjacent
half-open intervals can share the same recording time.

Point queries return the living record or absence. `timeline` includes gaps,
tombstones and the recording instant for each winning interval. It omits
deleted payloads. To ask a historical graph question, materialize the closed
snapshot at **both** clocks and query that snapshot. If a live dependent
record would lose its owner or reference, the snapshot check fails explicitly.

The reference implementation revalidates a bounded history in memory.
Use a durable append log, a single authoritative ordering and a transaction
for concurrent writers. Authorization and retention govern all historical
reads. A tombstone is a logical event. Earlier sensitive data remains in
the underlying log. Establish a separate erasure policy before production.



The synthetic Cup and Ledger records are adapted from [example-team](https://github.com/fjellgrunn/example-team/tree/785acd728d555d5a5e91841f5bb22b3ba64e72cc/fixtures) under Apache-2.0.
