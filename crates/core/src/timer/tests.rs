// 定时器调度队列单元测试：覆盖周期、单次延时、墙上时刻、休眠合并、取消与配额。

use super::MAX_TIMERS_PER_INSTANCE;
use super::TimerKind;
use super::TimerOwner;
use super::TimerQueue;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;

const WALL_BASE: i64 = 1_700_000_000_000;

// 组装一条注册参数，避免每个用例重复解析标识。
fn sample_target() -> anyhow::Result<(PageConnectionId, WorkspaceId, PluginId)> {
    Ok((
        PageConnectionId(1),
        WorkspaceId::parse("w-00")?,
        PluginId::parse("local.clock")?,
    ))
}

// 注册一条定时器并返回 id。
fn register(
    queue: &mut TimerQueue,
    kind: TimerKind,
    id: u64,
    now_cont: u64,
    now_wall: i64,
) -> anyhow::Result<()> {
    let (connection, workspace, plugin) = sample_target()?;
    queue.register(
        connection,
        workspace,
        plugin,
        "clock.local.w-00.localhost",
        id,
        kind,
        now_cont,
        now_wall,
    )
}

// 覆盖：every 首次触发在 ms 之后，注册时刻不立刻触发；正常触发 missed=0、elapsed=周期。
#[test]
fn every_first_fire_waits_one_period() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    register(&mut queue, TimerKind::Every { ms: 1000 }, 1, 500, WALL_BASE)?;
    assert_eq!(queue.next_wait_ms(1499, WALL_BASE, 1000), 1);
    assert!(queue.collect_due(1499, WALL_BASE).is_empty());

    assert_eq!(queue.next_wait_ms(1500, WALL_BASE, 1000), 0);
    let fires = queue.collect_due(1500, WALL_BASE + 1000);
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].id, 1);
    assert_eq!(fires[0].now_ms, WALL_BASE + 1000);
    assert_eq!(fires[0].elapsed_ms, 1000);
    assert_eq!(fires[0].missed, 0);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue.next_wait_ms(1500, WALL_BASE + 1000, 1000), 1000);
    Ok(())
}

// 覆盖：合盖睡两小时后错过的周期只补一次回调，missed 报告跳过次数。
#[test]
fn every_coalesces_missed_periods_after_sleep() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    register(&mut queue, TimerKind::Every { ms: 1000 }, 1, 0, WALL_BASE)?;
    // 睡了两小时（7_200_000 ms）后醒来，首次到期点是 1000。
    let wake_cont = 7_200_000;
    let fires = queue.collect_due(wake_cont, WALL_BASE + 7_200_000);
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].missed, 7199);
    assert_eq!(fires[0].elapsed_ms, 7_200_000);
    assert_eq!(fires[0].now_ms, WALL_BASE + 7_200_000);
    // 下一到期点推进到 7_201_000，不会立刻再次触发
    assert_eq!(queue.next_wait_ms(wake_cont, WALL_BASE, 1000), 1000);
    assert!(queue.collect_due(wake_cont + 999, WALL_BASE).is_empty());
    let next = queue.collect_due(wake_cont + 1000, WALL_BASE);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].missed, 0);
    assert_eq!(next[0].elapsed_ms, 1000);
    Ok(())
}

// 覆盖：after 只触发一次，elapsed 为距注册时刻的毫秒数，触发后自动移除。
#[test]
fn after_fires_once_with_elapsed() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    register(&mut queue, TimerKind::After { ms: 500 }, 2, 100, WALL_BASE)?;
    assert_eq!(queue.next_wait_ms(599, WALL_BASE, 1000), 1);
    assert!(queue.collect_due(599, WALL_BASE).is_empty());
    let fires = queue.collect_due(600, WALL_BASE + 500);
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].missed, 0);
    assert_eq!(fires[0].elapsed_ms, 500);
    assert_eq!(fires[0].now_ms, WALL_BASE + 500);
    assert!(queue.is_empty());
    assert_eq!(queue.domain_count("clock.local.w-00.localhost"), 0);
    assert!(queue.collect_due(900, WALL_BASE + 800).is_empty());
    Ok(())
}

// 覆盖：at 传入过去时刻立刻到期；未来时刻按墙上时钟等待，改时钟后下次计算自动适应。
#[test]
fn at_uses_wall_clock_and_fires_past_immediately() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    register(&mut queue, TimerKind::At { time_ms: 1000 }, 3, 0, 2000)?;
    assert_eq!(queue.next_wait_ms(0, 2000, 1000), 0);
    let fires = queue.collect_due(0, 2000);
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].missed, 0);
    assert_eq!(fires[0].elapsed_ms, 0);
    assert_eq!(fires[0].now_ms, 2000);
    assert!(queue.is_empty());

    register(&mut queue, TimerKind::At { time_ms: 5000 }, 4, 0, 2000)?;
    assert_eq!(queue.next_wait_ms(0, 2000, 1000), 1000);
    assert_eq!(queue.next_wait_ms(0, 2000, 5000), 3000);
    assert!(queue.collect_due(0, 4999).is_empty());
    // 用户把系统时间提前到 5000 后立刻触发，elapsed 是距注册时刻
    let fires = queue.collect_due(0, 5000);
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].elapsed_ms, 3000);
    assert_eq!(fires[0].now_ms, 5000);
    Ok(())
}

// 覆盖：取消幂等；连接断开清理该连接定时器；实例清理释放域配额。
#[test]
fn clear_is_idempotent_and_connection_cleanup_releases_quota() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    let (connection, workspace, plugin) = sample_target()?;
    let domain = "clock.local.w-00.localhost";
    queue.register(
        connection,
        workspace.clone(),
        plugin.clone(),
        domain,
        1,
        TimerKind::Every { ms: 100 },
        0,
        WALL_BASE,
    )?;
    queue.register(
        connection,
        workspace,
        plugin,
        domain,
        2,
        TimerKind::After { ms: 200 },
        0,
        WALL_BASE,
    )?;
    assert_eq!(queue.len(), 2);
    assert!(queue.clear(connection, 1));
    assert!(!queue.clear(connection, 1));
    assert_eq!(queue.domain_count(domain), 1);

    // 清理连接后记录与配额都归零
    assert_eq!(queue.clear_connection(connection), 1);
    assert_eq!(queue.domain_count(domain), 0);
    assert!(queue.is_empty());

    // 实例级清理同样移除记录
    let (connection2, workspace2, plugin2) = sample_target()?;
    queue.register(
        PageConnectionId(connection2.0 + 1),
        workspace2,
        plugin2,
        domain,
        3,
        TimerKind::Every { ms: 100 },
        0,
        WALL_BASE,
    )?;
    assert_eq!(queue.clear_instance(domain), 1);
    assert_eq!(queue.domain_count(domain), 0);
    Ok(())
}

// 覆盖：每实例 1024 上限返回 TOO_MANY；同连接同 id 重放替换不增加配额。
#[test]
fn enforces_instance_timer_limit_and_replaces_on_replay() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    let (connection, workspace, plugin) = sample_target()?;
    let domain = "clock.local.w-00.localhost";
    for id in 1..=(MAX_TIMERS_PER_INSTANCE as u64) {
        queue.register(
            connection,
            workspace.clone(),
            plugin.clone(),
            domain,
            id,
            TimerKind::Every { ms: 60_000 },
            0,
            WALL_BASE,
        )?;
    }
    assert_eq!(queue.domain_count(domain), MAX_TIMERS_PER_INSTANCE);
    let overflow = queue.register(
        connection,
        workspace.clone(),
        plugin.clone(),
        domain,
        (MAX_TIMERS_PER_INSTANCE as u64) + 1,
        TimerKind::After { ms: 1000 },
        0,
        WALL_BASE,
    );
    let error = match overflow {
        Ok(()) => anyhow::bail!("overflow should fail"),
        Err(error) => error,
    };
    let cogx = match error.downcast_ref::<crate::error::CogxError>() {
        Some(value) => value,
        None => anyhow::bail!("overflow error should be CogxError"),
    };
    assert_eq!(cogx.code, crate::contract::ErrorCode::TooMany);

    // 重放同一条 id 直接替换，不触发上限
    queue.register(
        connection,
        workspace.clone(),
        plugin.clone(),
        domain,
        1,
        TimerKind::Every { ms: 60_000 },
        10,
        WALL_BASE,
    )?;
    assert_eq!(queue.domain_count(domain), MAX_TIMERS_PER_INSTANCE);
    // 清掉一条后再加新 id 可以成功
    assert!(queue.clear(connection, 1));
    queue.register(
        connection,
        workspace,
        plugin,
        domain,
        (MAX_TIMERS_PER_INSTANCE as u64) + 1,
        TimerKind::After { ms: 1000 },
        10,
        WALL_BASE,
    )?;
    assert_eq!(queue.domain_count(domain), MAX_TIMERS_PER_INSTANCE);
    Ok(())
}

// 覆盖：内部定时任务与插件定时器共用队列，触发后携带内部归属与调度域。
#[test]
fn internal_timer_fires_with_internal_owner() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    queue.register_internal(
        "internal.theme_schedule",
        1,
        TimerKind::At {
            time_ms: WALL_BASE + 60_000,
        },
        0,
        WALL_BASE,
    )?;
    assert_eq!(queue.domain_count("internal.theme_schedule"), 1);
    assert_eq!(queue.next_wait_ms(0, WALL_BASE, 1000), 1000);
    // 同一内部任务重复注册直接替换，不增加记录数。
    queue.register_internal(
        "internal.theme_schedule",
        1,
        TimerKind::At {
            time_ms: WALL_BASE + 60_000,
        },
        0,
        WALL_BASE,
    )?;
    assert_eq!(queue.len(), 1);
    let fires = queue.collect_due(0, WALL_BASE + 60_000);
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].id, 1);
    assert_eq!(fires[0].domain, "internal.theme_schedule");
    assert_eq!(fires[0].owner, TimerOwner::Internal);
    assert!(queue.is_empty());
    Ok(())
}

// 覆盖：参数非法被拒；取消后的过期堆条目被惰性跳过；等待时间受心跳上限约束。
#[test]
fn validates_kind_and_skips_stale_heap_items() -> anyhow::Result<()> {
    let mut queue = TimerQueue::new();
    assert!(register(&mut queue, TimerKind::Every { ms: 0 }, 1, 0, WALL_BASE).is_err());
    assert!(register(&mut queue, TimerKind::After { ms: 0 }, 1, 0, WALL_BASE).is_err());
    assert!(register(&mut queue, TimerKind::At { time_ms: 0 }, 1, 0, WALL_BASE).is_err());

    register(&mut queue, TimerKind::Every { ms: 10 }, 1, 0, WALL_BASE)?;
    assert!(queue.clear(PageConnectionId(1), 1));
    register(&mut queue, TimerKind::After { ms: 20 }, 2, 0, WALL_BASE)?;
    // 堆中残留 id=1 的旧条目，等待计算应跳过它
    assert_eq!(queue.next_wait_ms(0, WALL_BASE, 1000), 20);
    assert!(queue.collect_due(10, WALL_BASE).is_empty());
    let fires = queue.collect_due(20, WALL_BASE);
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].id, 2);

    // 到期点远大于心跳上限时等待被限制为 1000ms
    queue.register(
        PageConnectionId(2),
        WorkspaceId::parse("w-00")?,
        PluginId::parse("local.clock")?,
        "clock.local.w-01.localhost",
        9,
        TimerKind::After { ms: 5000 },
        100,
        WALL_BASE,
    )?;
    assert_eq!(queue.next_wait_ms(100, WALL_BASE, 1000), 1000);
    Ok(())
}
