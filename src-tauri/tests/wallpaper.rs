// 壁纸模式集成测试：全局槽位轮转、单实例与后运行保留、切模式清槽、启动恢复与清理联动。

mod common;

use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::WallpaperMonitor;
use cogx_core::contract::WallpaperSlotTarget;
use cogx_core::contract::WallpaperTargetKind;
use cogx_core::contract::WorkspaceId;
use cogx_tauri::window::WindowRequest;
use common::TempEnv;
use common::connect_ws;
use common::request;
use serde_json::json;

// 构造测试用的平台无关显示器视图。
fn monitor(id: &str, name: &str, primary: bool, x: i32) -> WallpaperMonitor {
    WallpaperMonitor {
        display_id: id.to_string(),
        name: name.to_string(),
        primary,
        x,
        y: 0,
        width: 1920,
        height: 1080,
        scale_factor: 1.0,
    }
}

// 读取槽位列表并按显示器短 ID 查找。
async fn slots(
    server: &cogx_tauri::server::ServerHandle,
    monitors: Vec<WallpaperMonitor>,
) -> anyhow::Result<Vec<cogx_core::contract::WallpaperSlotView>> {
    let result = server
        .state
        .core
        .call(move |core| core.wallpaper_slots(&monitors))
        .await?;
    Ok(result.items)
}

// 覆盖：快捷启动按序号轮转并推进游标，全满后从 1 覆盖；同目标运行不重复占槽。
#[tokio::test]
async fn wallpaper_rotation_replace_and_last_wins() -> anyhow::Result<()> {
    let env = TempEnv::create("wallpaper-rotate")?;
    env.disable_startup_plugins()?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    env.add_plugin("beta", common::PLUGIN_INDEX)?;
    env.add_plugin("gamma", common::PLUGIN_INDEX)?;
    env.add_plugin("delta", common::PLUGIN_INDEX)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let ws_for_open = workspace_id.clone();
    server
        .state
        .core
        .call(move |core| core.open_workspace(&ws_for_open))
        .await??;
    while windows.try_recv().is_ok() {}

    let d1 = monitor("display1", "DISPLAY1", true, 0);
    let d2 = monitor("display2", "DISPLAY2", false, 1920);
    let d3 = monitor("display3", "DISPLAY3", false, 3840);
    let monitors = vec![d1.clone(), d2.clone(), d3.clone()];

    for name in ["alpha", "beta", "gamma"] {
        let target_id = format!("local.{name}");
        let ws = workspace_id.clone();
        let monitors_for_core = monitors.clone();
        server
            .state
            .core
            .call(move |core| {
                core.start_wallpaper_target(
                    &ws,
                    WallpaperTargetKind::Plugin,
                    &target_id,
                    &monitors_for_core,
                )
            })
            .await??;
        let request = loop {
            let next = windows.recv().await;
            if matches!(next, Some(WindowRequest::SyncShortcuts)) {
                continue;
            }
            break next;
        };
        assert!(
            matches!(
                request,
                Some(WindowRequest::OpenWallpaper {
                    target: cogx_core::runtime::window_request::WallpaperWindowTarget::Plugin { .. },
                    ..
                })
            ),
            "expected OpenWallpaper request"
        );
    }
    let current = slots(&server, monitors.clone()).await?;
    assert_eq!(
        current[0].target.as_ref().map(|t| t.target_id.as_str()),
        Some("local.alpha")
    );
    assert_eq!(
        current[1].target.as_ref().map(|t| t.target_id.as_str()),
        Some("local.beta")
    );
    assert_eq!(
        current[2].target.as_ref().map(|t| t.target_id.as_str()),
        Some("local.gamma")
    );
    assert!(current.iter().all(|slot| slot.running));
    assert_eq!(current[0].index, 1);
    assert!(current[0].primary);

    // 再次以壁纸模式启动已在运行的 alpha：不重复占槽、不产生新窗口请求。
    let ws = workspace_id.clone();
    let monitors_for_core = monitors.clone();
    server
        .state
        .core
        .call(move |core| {
            core.start_wallpaper_target(
                &ws,
                WallpaperTargetKind::Plugin,
                "local.alpha",
                &monitors_for_core,
            )
        })
        .await??;
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    while let Ok(extra) = windows.try_recv() {
        assert!(
            !matches!(extra, WindowRequest::OpenWallpaper { .. }),
            "already running wallpaper should not open another window: {extra:?}"
        );
    }

    // 槽位全满时再次快捷启动 delta：按游标覆盖槽位 1，替换 alpha。
    let ws = workspace_id.clone();
    let monitors_for_core = monitors.clone();
    server
        .state
        .core
        .call(move |core| {
            core.start_wallpaper_target(
                &ws,
                WallpaperTargetKind::Plugin,
                "local.delta",
                &monitors_for_core,
            )
        })
        .await??;
    let replaced = slots(&server, monitors.clone()).await?;
    assert_eq!(
        replaced[0].target.as_ref().map(|t| t.target_id.as_str()),
        Some("local.delta")
    );
    assert!(replaced[0].running);
    let running_instances = server
        .state
        .core
        .call(|core| core.list_running_plugins(&WorkspaceId::parse("w-00")?))
        .await??;
    assert!(
        running_instances
            .iter()
            .all(|instance| instance.plugin_id.as_str() != "local.alpha"),
        "replaced alpha instance should be terminated"
    );

    // 同一插件在显示器 1、显示器 2 都选中时，后启动覆盖先启动：显示器 1 停止但保留选择。
    let alpha_id = PluginId::parse("local.alpha")?;
    let target = WallpaperSlotTarget {
        workspace_id: workspace_id.clone(),
        kind: WallpaperTargetKind::Plugin,
        target_id: "local.alpha".to_string(),
    };
    let d1_id = d1.display_id.clone();
    let target_first = target.clone();
    server
        .state
        .core
        .call(move |core| core.set_wallpaper_slot(&d1_id, Some(target_first)))
        .await??;
    let d1_id = d1.display_id.clone();
    server
        .state
        .core
        .call(move |core| core.start_wallpaper_slot(&d1_id))
        .await??;
    let d2_id = d2.display_id.clone();
    let target_second = target.clone();
    server
        .state
        .core
        .call(move |core| core.set_wallpaper_slot(&d2_id, Some(target_second)))
        .await??;
    let d2_id = d2.display_id.clone();
    server
        .state
        .core
        .call(move |core| core.start_wallpaper_slot(&d2_id))
        .await??;
    let after_second = slots(&server, monitors.clone()).await?;
    assert!(!after_second[0].running);
    assert!(after_second[1].running);
    assert_eq!(
        after_second[1]
            .target
            .as_ref()
            .map(|t| t.target_id.as_str()),
        Some("local.alpha")
    );
    let running_instances = server
        .state
        .core
        .call(|core| core.list_running_plugins(&WorkspaceId::parse("w-00")?))
        .await??;
    let alpha_instances: Vec<_> = running_instances
        .iter()
        .filter(|instance| instance.plugin_id == alpha_id)
        .collect();
    assert_eq!(alpha_instances.len(), 1, "single instance invariant");
    assert_eq!(alpha_instances[0].mode, PluginMode::Wallpaper);

    // 停止壁纸：保留槽位选择，仅运行标记置假。
    let d2_id = d2.display_id.clone();
    server
        .state
        .core
        .call(move |core| core.stop_wallpaper_slot(&d2_id))
        .await??;
    let stopped = slots(&server, monitors.clone()).await?;
    assert!(!stopped[1].running);
    assert_eq!(
        stopped[1].target.as_ref().map(|t| t.target_id.as_str()),
        Some("local.alpha")
    );

    // 切回 dock 模式：结束壁纸并清空原显示器槽位选择。
    let d2_id = d2.display_id.clone();
    server
        .state
        .core
        .call(move |core| core.start_wallpaper_slot(&d2_id))
        .await??;
    let ws = workspace_id.clone();
    let alpha_for_switch = alpha_id.clone();
    server
        .state
        .core
        .call(move |core| core.switch_plugin_mode(&ws, &alpha_for_switch, PluginMode::Dock))
        .await??;
    let switched = slots(&server, monitors).await?;
    assert!(switched[1].target.is_none());
    assert!(!switched[1].running);
    Ok(())
}

// 覆盖：壁纸状态落盘后重启恢复；显示器缺失复位运行标记；禁用/取消添加插件清理槽位。
#[tokio::test]
async fn wallpaper_restore_and_cleanup_on_plugin_changes() -> anyhow::Result<()> {
    let env = TempEnv::create("wallpaper-restore")?;
    env.disable_startup_plugins()?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let (server, mut windows) = env.start_with_windows(5).await?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let ws_for_open = workspace_id.clone();
    server
        .state
        .core
        .call(move |core| core.open_workspace(&ws_for_open))
        .await??;
    while windows.try_recv().is_ok() {}

    let d1 = monitor("display1", "DISPLAY1", true, 0);
    let monitors = vec![d1.clone()];
    let ws = workspace_id.clone();
    let monitors_for_core = monitors.clone();
    server
        .state
        .core
        .call(move |core| {
            core.start_wallpaper_target(
                &ws,
                WallpaperTargetKind::Plugin,
                "local.alpha",
                &monitors_for_core,
            )
        })
        .await??;
    assert!(slots(&server, monitors.clone()).await?[0].running);
    while windows.try_recv().is_ok() {}
    drop(server);

    // 重启同一临时目录：全局 wallpaper.json 保留运行状态，显示器存在时按状态恢复。
    let (second_server, mut second_windows) = env.start_with_windows(5).await?;
    let monitors_for_restore = monitors.clone();
    second_server
        .state
        .core
        .call(move |core| {
            core.restore_wallpapers(&monitors_for_restore);
        })
        .await?;
    let restored = slots(&second_server, monitors.clone()).await?;
    assert!(restored[0].running);
    assert_eq!(
        restored[0].target.as_ref().map(|t| t.target_id.as_str()),
        Some("local.alpha")
    );
    let request = common::wait_for_window_request(&mut second_windows, |request| {
        matches!(request, WindowRequest::OpenWallpaper { .. })
    })
    .await?;
    assert!(request.is_some(), "restore should open wallpaper window");
    second_server
        .state
        .core
        .call(|core| core.stop_wallpaper_slot("display1"))
        .await??;
    while second_windows.try_recv().is_ok() {}

    // 再次启动为运行态后，模拟显示器缺失的恢复：只复位运行标记，保留目标选择。
    let d1_id = d1.display_id.clone();
    second_server
        .state
        .core
        .call(move |core| core.start_wallpaper_slot(&d1_id))
        .await??;
    let empty_monitors: Vec<WallpaperMonitor> = Vec::new();
    second_server
        .state
        .core
        .call(move |core| {
            core.restore_wallpapers(&empty_monitors);
        })
        .await?;
    // 目标仍在全局存储里，但显示器缺失时不算运行；用正常显示器列表读取确认目标保留且未运行。
    let after_missing = slots(&second_server, monitors.clone()).await?;
    assert!(!after_missing[0].running);
    assert!(after_missing[0].target.is_some());
    let _ = d1;
    Ok(())
}

// 覆盖：快速切换运行形态后，旧窗口代际的迟到销毁事件不会误杀新实例。
#[tokio::test]
async fn stale_launch_cleanup_does_not_terminate_new_instance() -> anyhow::Result<()> {
    let env = TempEnv::create("wallpaper-launch")?;
    env.disable_startup_plugins()?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let (server, _windows) = env.start_with_windows(5).await?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let ws_for_open = workspace_id.clone();
    server
        .state
        .core
        .call(move |core| core.open_workspace(&ws_for_open))
        .await??;
    let plugin_id = PluginId::parse("local.alpha")?;
    let ws = workspace_id.clone();
    let plugin_for_open = plugin_id.clone();
    server
        .state
        .core
        .call(move |core| core.open_plugin(&ws, &plugin_for_open))
        .await??;
    let first_launch = server
        .state
        .core
        .call(move |core| {
            let workspace_id = WorkspaceId::parse("w-00")?;
            let plugin_id = PluginId::parse("local.alpha")?;
            let launch = core.with_tokens(|tokens| {
                tokens
                    .find_plugin(&workspace_id, &plugin_id)
                    .and_then(|(_, entry)| entry.launch_id())
            });
            let domain = "alpha.local.w-00.localhost".to_string();
            Ok::<_, anyhow::Error>((domain, launch))
        })
        .await??;
    let (domain, first_launch_id) = first_launch;
    let first_launch_id = first_launch_id.ok_or_else(|| anyhow::anyhow!("missing launch id"))?;
    let ws = workspace_id.clone();
    let plugin_for_switch = plugin_id.clone();
    server
        .state
        .core
        .call(move |core| core.switch_plugin_mode(&ws, &plugin_for_switch, PluginMode::Solo))
        .await??;
    let second_launch_id = server
        .state
        .core
        .call(move |core| {
            let workspace_id = WorkspaceId::parse("w-00")?;
            let plugin_id = PluginId::parse("local.alpha")?;
            Ok::<_, anyhow::Error>(core.with_tokens(|tokens| {
                tokens
                    .find_plugin(&workspace_id, &plugin_id)
                    .and_then(|(_, entry)| entry.launch_id())
            }))
        })
        .await??;
    let second_launch_id =
        second_launch_id.ok_or_else(|| anyhow::anyhow!("missing new launch id"))?;
    assert!(second_launch_id > first_launch_id);
    // 旧代际迟到清理被忽略，新实例保持运行。
    let stale_domain = domain.clone();
    let stale_killed = server
        .state
        .core
        .call(move |core| core.terminate_instance_if_launch(&stale_domain, first_launch_id))
        .await?;
    assert!(!stale_killed, "stale launch cleanup must be ignored");
    let running = server
        .state
        .core
        .call(|core| core.list_running_plugins(&WorkspaceId::parse("w-00")?))
        .await??;
    assert_eq!(running.len(), 1);
    // 当前代际清理正常终止实例。
    let live_killed = server
        .state
        .core
        .call(move |core| core.terminate_instance_if_launch(&domain, second_launch_id))
        .await?;
    assert!(live_killed);
    Ok(())
}

// 覆盖：无窗口层时 wallpaper.list 与 preset.run_mode 等宿主方法可调用且不崩溃。
#[tokio::test]
async fn wallpaper_host_list_without_windows_and_plugin_cleanup() -> anyhow::Result<()> {
    let env = TempEnv::create("wallpaper-host")?;
    env.disable_startup_plugins()?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let host_token = env.host_token(port).await?;
    let host_host = format!("cogx.localhost:{port}");
    let mut host = connect_ws(port, &host_host).await?;
    let listed = request(&mut host, 1, &host_token, "wallpaper.list", json!({})).await?;
    assert_eq!(listed["ok"], true);
    assert_eq!(listed["data"]["items"].as_array().map(Vec::len), Some(0));

    // 启用插件后直接写入槽位目标，再通过 plugin.set 禁用/取消添加触发清理。
    let target = WallpaperSlotTarget {
        workspace_id: WorkspaceId::parse("w-00")?,
        kind: WallpaperTargetKind::Plugin,
        target_id: "local.alpha".to_string(),
    };
    let d1 = monitor("display1", "DISPLAY1", true, 0);
    server
        .state
        .core
        .call(move |core| core.set_wallpaper_slot("display1", Some(target)))
        .await??;
    let before = slots(&server, vec![d1.clone()]).await?;
    assert_eq!(
        before[0].target.as_ref().map(|t| t.target_id.as_str()),
        Some("local.alpha")
    );
    let disabled = request(
        &mut host,
        2,
        &host_token,
        "plugin.update",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha", "enabled": false }),
    )
    .await?;
    assert_eq!(disabled["ok"], true);
    let after = slots(&server, vec![d1]).await?;
    assert!(after[0].target.is_none());
    Ok(())
}
