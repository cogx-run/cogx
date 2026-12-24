// 单写者执行器单元测试：验证任务串行、线程归属、入队顺序与延迟任务。

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::thread::ThreadId;
use std::time::Duration;

use crate::contract::UiLabels;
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
    let expected = UiLabels {
        control_window_title: "first".to_string(),
        ..UiLabels::default()
    };
    let second = UiLabels {
        control_window_title: "second".to_string(),
        ..UiLabels::default()
    };
    let write_handle = handle.clone();
    let write_labels = expected.clone();
    write_handle.call_blocking(move |core| core.set_ui_labels(write_labels))?;
    let read_handle = handle.clone();
    let seen = read_handle.call_blocking(|core| core.ui_labels())?;
    assert_eq!(seen.control_window_title, "first");
    handle.call_blocking(move |core| core.set_ui_labels(second))?;
    let seen = handle.call_blocking(|core| core.ui_labels())?;
    assert_eq!(seen.control_window_title, "second");
    drop(handle);
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：延迟任务到期后与普通任务走同一队列，期间入队的普通任务先执行。
#[test]
fn runs_delayed_job_after_enqueued_work() -> anyhow::Result<()> {
    let (handle, root) = spawn_test_core("actor-delay")?;
    let labels = UiLabels {
        control_window_title: "delayed".to_string(),
        ..UiLabels::default()
    };
    handle.schedule_after(Duration::from_millis(30), move |core| {
        core.set_ui_labels(labels);
    })?;
    let immediate = handle.call_blocking(|core| core.ui_labels())?;
    assert_ne!(immediate.control_window_title, "delayed");
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let seen = handle.call_blocking(|core| core.ui_labels())?;
        if seen.control_window_title == "delayed" {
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
    let labels = UiLabels {
        control_window_title: "self".to_string(),
        ..UiLabels::default()
    };
    handle.call_blocking(move |core| {
        core.schedule_after(Duration::from_millis(20), move |core| {
            core.set_ui_labels(labels);
        });
    })?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let seen = handle.call_blocking(|core| core.ui_labels())?;
        if seen.control_window_title == "self" {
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
