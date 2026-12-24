use fjell_schema::domain;
use fjell_time::{Error, append, as_of, history, snapshot_at, timeline};
use serde_json::{Value as V, json};
fn read(name: &str) -> V {
    serde_json::from_str(&std::fs::read_to_string(format!("fixtures/{name}.json")).unwrap())
        .unwrap()
}
const S: &str = "travel/demo";
#[test]
fn beliefs() {
    let d = domain(&read("ledger")).unwrap();
    let x = read("history");
    let h = history(&d, S, &x["events"]).unwrap();
    for q in x["queries"].as_array().unwrap() {
        let row = as_of(
            &d,
            &h,
            S,
            &x["key"],
            q["effective"].as_str().unwrap(),
            q["knownAt"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(row["amountMinor"], q["amountMinor"]);
    }
    let spans = timeline(
        &d,
        &h,
        S,
        &x["key"],
        "2026-11-01T00:00:00.000Z",
        "2026-11-12T00:00:00.000Z",
        "2026-11-07T00:00:00.000Z",
    )
    .unwrap();
    assert_eq!(spans.len(), 4);
    assert_eq!(spans[0]["status"], "missing");
    assert_eq!(spans[1]["record"]["amountMinor"], -1150);
    assert_eq!(spans[2]["record"]["amountMinor"], -900);
    assert_eq!(spans[3]["status"], "deleted");
    assert!(spans[3]["record"].is_null());
    assert_eq!(spans[1]["recorded"], x["events"][6]["recorded"]);
    assert_eq!(
        snapshot_at(
            &d,
            &h,
            S,
            "2026-11-10T00:00:00.000Z",
            "2026-11-07T00:00:00.000Z"
        )
        .unwrap()
        .len(),
        4
    );
}
#[test]
fn append_integrity() {
    let d = domain(&read("ledger")).unwrap();
    let x = read("history");
    let e = x["events"].as_array().unwrap();
    let h = history(&d, S, &x["events"]).unwrap();
    assert_eq!(append(&d, &h, S, &e[2]).unwrap(), h);
    assert_eq!(
        append(&d, &history(&d, S, &json!(&e[..7])).unwrap(), S, &e[7]).unwrap(),
        h
    );
    assert_eq!(history(&d, S, &json!([e[7], e[0]])), Err(Error::Order));
    assert_eq!(history(&d, S, &json!([e[2], e[2]])), Err(Error::Ambiguous));
    let mut bad = e[0].clone();
    bad["until"] = bad["effective"].clone();
    assert_eq!(history(&d, S, &json!([bad])), Err(Error::Interval));
    let date = e[0]["effective"].as_str().unwrap();
    assert_eq!(
        as_of(&d, &h, "other", &x["key"], date, date),
        Err(Error::Scope)
    );
    let partial = history(&d, S, &json!([e[2]])).unwrap();
    assert!(matches!(
        snapshot_at(&d, &partial, S, date, date),
        Err(Error::Schema(_))
    ));
    for t in [
        "2026-02-29T00:00:00.000Z",
        "2026-11-02T00:00:00Z",
        "2026-11-02T24:00:00.000Z",
        "0000-01-01T00:00:00.000Z",
    ] {
        assert_eq!(as_of(&d, &h, S, &x["key"], t, date), Err(Error::Clock));
    }
}
#[test]
fn expiry() {
    let d = domain(&read("ledger")).unwrap();
    let x = read("history");
    let e = &x["events"];
    let short = history(&d, S, &json!([e[2], e[6]])).unwrap();
    assert_eq!(
        as_of(
            &d,
            &short,
            S,
            &x["key"],
            e[6]["until"].as_str().unwrap(),
            e[6]["recorded"].as_str().unwrap()
        )
        .unwrap()["amountMinor"],
        -1250
    );
    let mut pair = json!([e[2], e[2]]);
    pair[0]["until"] = e[5]["effective"].clone();
    pair[1]["effective"] = e[5]["effective"].clone();
    assert!(history(&d, S, &pair).is_ok());
}
