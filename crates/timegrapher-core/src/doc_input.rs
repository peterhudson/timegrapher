//! What a JSON document says it was read from: the files and the settings,
//! the same for every surface that writes one.

use crate::clockstore::sidecar_path;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Describe the input files and the settings used. A recording made by
/// `timegrapher doctor --save` (or anything else that writes the same
/// sidecar) brings its device and mixer settings along.
pub fn input(files: &[PathBuf], settings: Value) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|f| {
            let mut v = json!({ "path": f.display().to_string() });
            if let Some(info) = std::fs::read_to_string(sidecar_path(f))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            {
                v["recording"] = info.get("recording").cloned().unwrap_or(info);
            }
            v
        })
        .collect();
    json!({ "files": files, "settings": settings })
}

/// `settings` with `usb_whine` where the take is read through the USB
/// whine filter (#3015); without it, as every take kept before it, where
/// the sound is read as it came.
pub fn with_usb_whine(
    mut settings: serde_json::Value,
    usb_whine: crate::whine::UsbWhine,
) -> serde_json::Value {
    if !usb_whine.is_off() {
        settings["usb_whine"] = serde_json::json!(usb_whine);
    }
    settings
}
