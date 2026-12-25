use crate::run::CheckCx as Cx;
use crate::{Result, fs, packs};
use serde_json::Value;

/// `deny.toml` denies what the floor denies and allows no licence outside the shared list.
pub fn run(cx: &Cx) -> Result<Vec<String>> {
    let floor: Value = packs::data("rust/files/deny-floor.toml", "deny floor")?;
    let config = fs::toml(&cx.root.join("deny.toml"))?;
    let mut findings = Vec::new();
    for key in fs::strings(floor.get("deny")) {
        let leaf = config.pointer(&format!("/{}", key.replacen('.', "/", 1)));
        let leaf = leaf.and_then(Value::as_str);
        if leaf != Some("deny") {
            let has = leaf.map_or("unset".to_owned(), |l| format!("\"{l}\""));
            findings.push(format!("deny.toml: {key} is {has}, the floor is \"deny\""));
        }
    }
    let shared: Vec<&str> = fs::strings(floor.get("licences")).collect();
    let allowed = fs::strings(config.pointer("/licenses/allow"));
    let outside = allowed.filter(|l| !shared.contains(l));
    findings.extend(
        outside.map(|l| format!("deny.toml: licence {l} is outside the shared allow-list")),
    );
    Ok(findings)
}
