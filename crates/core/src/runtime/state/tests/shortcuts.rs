// 快捷键运行时单元测试：全局热键只注册启用且至少有一个当前可用事件的绑定行。

use super::create_state;
use crate::contract::ShortcutUpdateParams;
use crate::test_support::create_temp_root;

// 覆盖：插件事件未加载时不占用系统热键，宿主动作行与混合行保留，停用行不返回。
#[test]
fn global_bindings_skip_disabled_and_unavailable_plugin_rows() -> anyhow::Result<()> {
    let root = create_temp_root("shortcut-global-bindings")?;
    let logs = root.join("logs");
    std::fs::create_dir_all(&logs)?;
    let shortcut_path = logs.join("shortcuts.json");
    std::fs::write(
        &shortcut_path,
        r#"{
            "version": 1,
            "global": [
                { "accelerator": "Ctrl+Alt+H", "events": ["host.control.open"], "enabled": true },
                { "accelerator": "Ctrl+Alt+P", "events": ["plugin:local.demo:toggle"], "enabled": true },
                { "accelerator": "Ctrl+Alt+M", "events": ["plugin:local.demo:toggle", "host.control.open"], "enabled": true },
                { "accelerator": "Ctrl+Alt+D", "events": ["host.control.open"], "enabled": false }
            ],
            "in_app": []
        }"#,
    )?;
    let state = create_state(logs)?;

    let bindings = state.shortcut_global_bindings();
    let accelerators: Vec<String> = bindings
        .iter()
        .map(|binding| binding.accelerator.clone())
        .collect();
    assert_eq!(accelerators, vec!["Ctrl+Alt+H", "Ctrl+Alt+M"]);

    // 列表接口仍返回全部绑定行，供管理页展示并允许用户编辑不可用行。
    let listed = state.shortcut_list();
    assert_eq!(listed.global.len(), 4);

    // 只更新应用内分组时同样能通过校验并写盘。
    state.shortcut_update(ShortcutUpdateParams {
        global: None,
        in_app: Some(Vec::new()),
    })?;
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}
