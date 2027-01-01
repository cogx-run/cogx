// 单写者执行器单元测试：验证任务串行、线程归属、入队顺序与延迟任务。

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::thread::ThreadId;
use std::time::Duration;

use crate::CogxError;
use crate::contract::ErrorCode;
use crate::contract::UiLanguage;
use crate::runtime::actor::CORE_QUEUE_CAPACITY;
use crate::runtime::actor::CoreHandle;
use crate::runtime::state::tests::create_state;

// 组装一个接入 Core 线程的测试句柄与临时目录；调用方负责清理目录。
fn spawn_test_core(tag: &str) -> anyhow::Result<(CoreHandle, std::path::PathBuf)> {
    let root = crate::test_support::create_temp_root(tag)?;
    let runtime = create_state(root.join("logs"))?;
    let handle = CoreHandle::spawn(runtime)?;
    Ok((handle, root))
}

// 覆盖：多线程并发提交的任务全部在同一个 Core 线程执行，且任意时刻只有一个任务在运行。
#[test]
fn runs_jobs_serially_on_single_core_thread() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-serial")?;
    let in_flight = Arc::new(AtomicUsize::new(0));
    let max_in_flight = Arc::new(AtomicUsize::new(0));
    let mut workers = Vec::new();
    for _ in 0..4 {
        let handle = handle.clone();
        let in_flight = Arc::clone(&in_flight);
        let max_in_flight = Arc::clone(&max_in_flight);
        workers.push(std::thread::spawn(
            move || -> anyhow::Result<Vec<ThreadId>> {
                let mut threads = Vec::new();
                for _ in 0..25 {
                    let in_flight = Arc::clone(&in_flight);
                    let max_in_flight = Arc::clone(&max_in_flight);
                    let thread_id = handle.call_blocking(move |_| {
                        let current = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                        max_in_flight.fetch_max(current, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_micros(200));
                        in_flight.fetch_sub(1, Ordering::SeqCst);
                        std::thread::current().id()
                    })?;
                    threads.push(thread_id);
                }
                Ok(threads)
            },
        ));
    }
    let mut all_threads = Vec::new();
    for worker in workers {
        all_threads.extend(
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("worker panicked"))??,
        );
    }
    assert_eq!(all_threads.len(), 100);
    let first = all_threads.first().copied();
    assert!(first.is_some());
    for thread_id in all_threads {
        assert_eq!(Some(thread_id), first);
    }
    assert_eq!(max_in_flight.load(Ordering::SeqCst), 1);
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：普通任务按入队顺序执行，后提交的任务能看到先提交任务写入的状态。
#[test]
fn preserves_enqueue_order() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-order")?;
    let write_handle = handle.clone();
    write_handle.call_blocking(move |core| core.set_language(UiLanguage::En))??;
    let read_handle = handle.clone();
    let seen = read_handle.call_blocking(|core| core.current_language())?;
    assert_eq!(seen, Some(UiLanguage::En));
    handle.call_blocking(move |core| core.set_language(UiLanguage::ZhCn))??;
    let seen = handle.call_blocking(|core| core.current_language())?;
    assert_eq!(seen, Some(UiLanguage::ZhCn));
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：延迟任务到期后与普通任务走同一队列，期间入队的普通任务先执行。
#[test]
fn runs_delayed_job_after_enqueued_work() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-delay")?;
    handle.schedule_after(Duration::from_millis(30), move |core| {
        let _ = core.set_language(UiLanguage::En);
    })?;
    let immediate = handle.call_blocking(|core| core.current_language())?;
    assert_ne!(immediate, Some(UiLanguage::En));
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let seen = handle.call_blocking(|core| core.current_language())?;
        if seen == Some(UiLanguage::En) {
            break;
        }
        if std::time::Instant::now() > deadline {
            return Err(anyhow::anyhow!("delayed job did not run in time"));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：Core 线程内的延迟任务通过运行时弱引用回到同一队列，到期后在 Core 线程执行。
#[test]
fn schedules_delayed_job_from_inside_core() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-self-schedule")?;
    handle.call_blocking(move |core| {
        core.schedule_after(Duration::from_millis(20), move |core| {
            let _ = core.set_language(UiLanguage::ZhCn);
        });
    })?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let seen = handle.call_blocking(|core| core.current_language())?;
        if seen == Some(UiLanguage::ZhCn) {
            break;
        }
        if std::time::Instant::now() > deadline {
            return Err(anyhow::anyhow!("self-scheduled job did not run in time"));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：在 Core 线程内同步等待自身会被拒绝，避免自锁死。
#[test]
fn rejects_blocking_call_on_core_thread() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-reentrant")?;
    let rejected = handle.call_blocking(|core| {
        let nested = core.self_handle();
        match nested {
            Some(handle) => handle.call_blocking(|_| ()).is_err(),
            None => false,
        }
    })?;
    assert!(rejected);
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：队列满时投递立即失败并返回 RATE_LIMITED，不阻塞调用方；深度在消息被取走后回落。
#[test]
fn rejects_when_queue_is_full_and_reports_rate_limited() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-full")?;
    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let blocker = handle.clone();
    let worker = std::thread::spawn(move || {
        blocker.call_blocking(move |_| {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
        })
    });
    started_rx
        .recv()
        .map_err(|_| anyhow::anyhow!("blocking job did not start"))?;
    let mut accepted = 0usize;
    let mut last_error: Option<anyhow::Error> = None;
    for _ in 0..(CORE_QUEUE_CAPACITY + 4) {
        match handle.schedule_after(Duration::from_secs(60), |_| {}) {
            Ok(()) => accepted += 1,
            Err(error) => {
                last_error = Some(error);
                break;
            }
        }
    }
    assert_eq!(accepted, CORE_QUEUE_CAPACITY);
    let error = last_error.ok_or_else(|| anyhow::anyhow!("queue should reject extra jobs"))?;
    let code = error.downcast_ref::<CogxError>().map(|item| item.code);
    assert_eq!(code, Some(ErrorCode::RateLimited));
    release_tx
        .send(())
        .map_err(|_| anyhow::anyhow!("release receiver dropped"))?;
    worker
        .join()
        .map_err(|_| anyhow::anyhow!("blocker thread panicked"))??;
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：Core 线程不持强引用，最后一个句柄释放后共享状态可被回收，线程能正常退出。
#[test]
fn releases_shared_state_after_last_handle_dropped() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-shutdown")?;
    let weak = handle.weak();
    drop(handle);
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        if weak.upgrade().is_none() {
            break;
        }
        if std::time::Instant::now() > deadline {
            return Err(anyhow::anyhow!(
                "core shared state is still held after all handles dropped"
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：is_actor_thread 只在 Core 线程任务内部返回 true，外部线程始终为 false。
#[test]
fn detects_actor_thread() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-thread-id")?;
    assert!(!handle.is_actor_thread());
    let probe = handle.clone();
    let inside = handle.call_blocking(move |_| probe.is_actor_thread())?;
    assert!(inside);
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}
