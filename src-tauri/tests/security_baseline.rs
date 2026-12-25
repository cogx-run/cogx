use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use serde_json::json;

// 覆盖：Tauri capability 只授权 weblet-* 远程窗口的两条 IPC 命令，宿主窗口没有任何 capability。
#[test]
fn capability_baseline_isolates_host_windows_and_weblet() -> anyhow::Result<()> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("capabilities");
    let mut files = Vec::new();
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        if entry.path().extension().and_then(|value| value.to_str()) == Some("json") {
            files.push(entry.file_name().to_string_lossy().to_string());
        }
    }
    files.sort();
    assert_eq!(files, vec!["weblet.json"]);

    let raw = fs::read_to_string(directory.join("weblet.json"))?;
    let capability: Value = serde_json::from_str(&raw)?;
    assert_eq!(capability["windows"], json!(["weblet-*"]));
    assert_eq!(capability["local"], json!(false));
    assert_eq!(
        capability["remote"]["urls"],
        json!(["http://*", "https://*"])
    );
    assert_eq!(
        capability["permissions"],
        json!(["allow-cogx-ipc", "allow-cogx-ipc-open"])
    );
    Ok(())
}
