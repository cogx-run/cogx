use crate::ALPHA_HTML;
use crate::BETA_HTML;
use crate::WEBLET_HTML;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::fetch_plugin_token;
use crate::common::request;
use crate::favorite_and_enable;
use crate::find_instance;
use crate::running_instances;
use serde_json::Value;
use serde_json::json;

// 覆盖：预设校验、打开嵌入、普通槽等 ready 后启动 Solo 槽、占位重启保留令牌与删除。
#[tokio::test]
async fn preset_lifecycle_slots_batch_and_reopen() -> anyhow::Result<()> {
    let env = TempEnv::create("presets-flow")?;
    env.set_open_on_startup(false)?;
    env.write_plugin_source("alpha", ALPHA_HTML)?;
    env.write_plugin_source("beta", BETA_HTML)?;
    env.write_plugin_source("site", WEBLET_HTML)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let mut host = connect_ws(port, &host_host).await?;

    let opened = request(
        &mut host,
        1,
        &host_token,
        "workspace.open",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(opened["ok"], true);
    favorite_and_enable(&mut host, &host_token, 2, "local.alpha").await?;
    favorite_and_enable(&mut host, &host_token, 4, "local.beta").await?;

    // Weblet 只能进 Solo 槽
    let weblet_in_panel = request(
        &mut host,
        6,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "bad",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.site", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(weblet_in_panel["ok"], false);
    assert_eq!(weblet_in_panel["error"]["code"], "INVALID_ARGUMENT");

    // 同一预设内插件不得重复
    let duplicated = request(
        &mut host,
        7,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "bad",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.alpha", null],
                "solo_slots": ["local.alpha"]
            }
        }),
    )
    .await?;
    assert_eq!(duplicated["ok"], false);
    assert_eq!(duplicated["error"]["code"], "INVALID_ARGUMENT");

    // 普通槽数量必须与布局匹配
    let wrong_slots = request(
        &mut host,
        8,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "bad",
                "mode": "dock",
                "layout": "four",
                "panel_slots": ["local.alpha", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(wrong_slots["ok"], false);
    assert_eq!(wrong_slots["error"]["code"], "INVALID_ARGUMENT");

    // 新建预设：普通槽 alpha，Solo 槽 beta
    let saved = request(
        &mut host,
        9,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "办公",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.alpha", null],
                "solo_slots": ["local.beta"]
            }
        }),
    )
    .await?;
    assert_eq!(saved["ok"], true);
    assert_eq!(saved["result"]["preset"]["preset_id"], "p-00");
    assert_eq!(saved["result"]["preset"]["running"], false);
    assert_eq!(saved["result"]["preset"]["running_place"], Value::Null);

    let listed = request(
        &mut host,
        10,
        &host_token,
        "preset.list",
        json!({ "workspace_id": "w-00" }),
    )
    .await?;
    assert_eq!(
        listed["result"]["presets"].as_array().map(Vec::len),
        Some(1)
    );

    // 打开嵌入预设：先启动普通槽 alpha
    let opened_preset = request(
        &mut host,
        11,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-00" }),
    )
    .await?;
    assert_eq!(opened_preset["ok"], true);
    assert_eq!(opened_preset["result"]["preset"]["running"], true);
    assert_eq!(
        opened_preset["result"]["preset"]["running_place"],
        "embedded"
    );

    // 批量启动不等待 ready：普通槽 alpha 与 Solo 槽 beta 依次创建令牌并立即唤醒。
    let instances = running_instances(&mut host, &host_token, 12).await?;
    let alpha = find_instance(&instances, "local.alpha")?;
    assert_eq!(alpha["mode"], "dock");
    assert_eq!(alpha["preset_id"], "p-00");
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["mode"], "solo");
    assert_eq!(beta["preset_id"], "p-00");
    let beta_token_before = fetch_plugin_token(port, "beta").await?;

    // 第二个嵌入预设包含已在别处运行的 beta：启动时不抢占、不重复启动
    let second = request(
        &mut host,
        14,
        &host_token,
        "preset.save",
        json!({
            "workspace_id": "w-00",
            "preset": {
                "preset_id": null,
                "name": "第二套",
                "mode": "dock",
                "layout": "two",
                "panel_slots": ["local.beta", null],
                "solo_slots": []
            }
        }),
    )
    .await?;
    assert_eq!(second["result"]["preset"]["preset_id"], "p-01");
    let opened_second = request(
        &mut host,
        15,
        &host_token,
        "preset.run",
        json!({ "workspace_id": "w-00", "preset_id": "p-01" }),
    )
    .await?;
    assert_eq!(opened_second["ok"], true);
    let instances = running_instances(&mut host, &host_token, 16).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["mode"], "solo");
    assert_eq!(beta["preset_id"], "p-00");

    // 占位页【在此处重新打开】：确认后保留原令牌并切换到新槽位 Dock 形态
    let reopened = request(
        &mut host,
        17,
        &host_token,
        "preset.reopen_slot",
        json!({ "workspace_id": "w-00", "preset_id": "p-01", "plugin_id": "local.beta" }),
    )
    .await?;
    assert_eq!(reopened["ok"], true);
    let instances = running_instances(&mut host, &host_token, 18).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["mode"], "dock");
    assert_eq!(beta["preset_id"], "p-01");
    let beta_token_after = fetch_plugin_token(port, "beta").await?;
    assert_eq!(beta_token_before, beta_token_after);

    // 删除预设后清空插件的预设归属，插件实例继续运行
    let deleted = request(
        &mut host,
        19,
        &host_token,
        "preset.delete",
        json!({ "workspace_id": "w-00", "preset_id": "p-01" }),
    )
    .await?;
    assert_eq!(deleted["result"]["removed"], true);
    let instances = running_instances(&mut host, &host_token, 20).await?;
    let beta = find_instance(&instances, "local.beta")?;
    assert_eq!(beta["preset_id"], Value::Null);
    Ok(())
}
