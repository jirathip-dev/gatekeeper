use super::{Ident, Inputs};
use crate::Result;
use crate::fetch::sha256_hex;
use gatekeeper_model::{Gate, Key, KeyParts, Shard, Unkeyed, Workspace};
use std::path::Path;

/// A gate's key and its parts, or why it has none.
pub type Keyed = std::result::Result<(Key, Box<KeyParts>), Unkeyed>;

/// # Errors
pub fn keyed(
    gate: &Gate,
    (shard, projects, files): (Shard, &[String], Option<&str>),
    ident: &Ident,
    (inputs, ws): (&Inputs, &Workspace),
    root: &Path,
) -> Result<Keyed> {
    if let Some(why) = Unkeyed::of(gate) {
        return Ok(Err(why));
    }
    let file = serde_json::to_string(gate)?;
    let parts = KeyParts {
        schema: 2,
        engine: ident.engine.clone(),
        gate: gate.id.clone(),
        gate_file: sha256_hex(file.as_bytes()),
        shard,
        projects: projects.to_vec(),
        platform: ident.platform.clone(),
        versions: ident.versions(gate, root),
        tools: ident.tools(gate)?,
        inputs: inputs.of(gate, projects, ws).1,
        files: files.map(str::to_owned),
    };
    let json = serde_json::to_string(&parts)?;
    Ok(Ok((Key(sha256_hex(json.as_bytes())), Box::new(parts))))
}
