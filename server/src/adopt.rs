//! A desktop profile's folder copied into `profiles/` is a profile here (ADR-1007). The desktop
//! lists only what `profiles.json` names, so at start every folder holding a database and missing
//! from the registry is added to it, named after its folder.

use crate::StartError;
use serde_json::{Value, json};
use std::path::Path;

pub(crate) fn copied_profiles(
    data_dir: &Path,
    folders: &sq_app_lib::profiles::Profiles,
) -> Result<(), StartError> {
    let profiles = data_dir.join("profiles");
    let Ok(entries) = std::fs::read_dir(&profiles) else {
        return Ok(());
    };
    let known: Vec<String> = folders.list()?.into_iter().map(|p| p.id).collect();
    let copied: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter(|id| plain_id(id) && !known.contains(id))
        .filter(|id| folders.db_path(id).is_file())
        .collect();
    if copied.is_empty() {
        return Ok(());
    }

    // Edited as JSON rather than through a type of our own, so fields upstream adds survive.
    let path = data_dir.join("profiles.json");
    let mut registry: Value = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({ "profiles": [] }),
        Err(e) => return Err(e.into()),
    };
    let list = registry
        .get_mut("profiles")
        .and_then(Value::as_array_mut)
        .ok_or("profiles.json has no profile list")?;
    let now = chrono::Utc::now().to_rfc3339();
    for id in copied {
        list.push(json!({ "id": id, "name": id, "created_at": now }));
    }
    let next = data_dir.join("profiles.json.tmp");
    std::fs::write(&next, serde_json::to_vec_pretty(&registry)?)?;
    std::fs::rename(&next, &path)?;
    Ok(())
}

/// A folder name that can travel as an id: in a path, in a URL, in `profiles.json`.
fn plain_id(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
