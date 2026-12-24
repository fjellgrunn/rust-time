use fjell_schema::domain;
use fjell_time::{as_of, history};
use serde_json::Value as V;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let d = domain(&serde_json::from_str(include_str!(
        "../fixtures/ledger.json"
    ))?)?;
    let f: V = serde_json::from_str(include_str!("../fixtures/history.json"))?;
    let scope = f["scope"].as_str().ok_or("scope")?;
    let h = history(&d, scope, &f["events"])?;
    for q in f["queries"].as_array().ok_or("queries")? {
        let t = q["effective"].as_str().ok_or("time")?;
        let k = q["knownAt"].as_str().ok_or("known")?;
        println!(
            "{t} {k} {}",
            as_of(&d, &h, scope, &f["key"], t, k)?["amountMinor"]
        );
    }
    Ok(())
}
