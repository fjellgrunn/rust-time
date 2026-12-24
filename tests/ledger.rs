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

#[test]
fn bounded_corrections_and_reversed_intervals() {
    let d = domain(&read("ledger")).unwrap();
    let x = read("history");
    let k = &x["key"];
    let stamp = |n: i32| format!("2027-01-{n:02}T00:00:00.000Z");
    let fact = |first, end: Option<i32>, known, amount: i32| {
        let mut row = x["events"][2]["record"].clone();
        row["amountMinor"] = json!(amount);
        json!({"record":row,"effective":stamp(first),"until":end.map(stamp),"recorded":stamp(known)})
    };
    let mut records = json!([
        fact(8, None, 1, 80),
        fact(2, Some(8), 1, 20),
        fact(3, Some(9), 2, 30),
        fact(5, Some(6), 3, 50),
        fact(1, Some(12), 11, 110)
    ]);
    records[1]["record"]["amountMinor"] = json!(20.0);
    records[1]["record"]["key"]["pk"] = json!(-0.0);
    let log = history(&d, S, &records).unwrap();
    assert_eq!(log["events"][1]["record"]["amountMinor"], json!(20));
    assert_eq!(log["events"][1]["record"]["key"]["pk"], json!(0));
    let cuts = timeline(&d, &log, S, k, &stamp(1), &stamp(11), &stamp(10)).unwrap();
    assert_eq!(cuts.len(), 6);
    for (c, (day, n)) in cuts.iter().zip([
        (1, V::Null),
        (2, json!(20)),
        (3, json!(30)),
        (5, json!(50)),
        (6, json!(30)),
        (9, json!(80)),
    ]) {
        assert_eq!(c["from"], stamp(day));
        assert_eq!(c["record"]["amountMinor"], n);
        assert_eq!(
            as_of(&d, &log, S, k, &stamp(day), &stamp(10)).unwrap(),
            c["record"]
        );
    }
    assert_eq!(
        timeline(&d, &log, S, k, &stamp(2), &stamp(10), &stamp(11))
            .unwrap()
            .len(),
        1
    );
    assert!(matches!(
        history(
            &d,
            S,
            &json!([records[0], records[1], fact(7, Some(10), 1, 70)])
        ),
        Err(Error::Ambiguous)
    ));
}
