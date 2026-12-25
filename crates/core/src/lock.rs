//! 互斥锁与读写锁辅助：统一处理锁中毒恢复，避免业务代码重复书写同样的样板。

use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::RwLock;
use std::sync::RwLockReadGuard;
use std::sync::RwLockWriteGuard;

/// 获取互斥锁；持锁线程崩溃导致中毒时沿用内部数据继续工作。
pub fn lock_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 获取读写锁读锁；中毒时继续读取内部数据。
pub fn read_recover<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 获取读写锁写锁；中毒时继续写入内部数据。
pub fn write_recover<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::lock_recover;
    use super::read_recover;
    use super::write_recover;
    use std::sync::Mutex;
    use std::sync::RwLock;

    // 覆盖：普通加锁、读锁与写锁在未中毒时都能正常读写。
    #[test]
    fn recovers_guard_when_lock_is_healthy() {
        let mutex = Mutex::new(1);
        {
            let mut guard = lock_recover(&mutex);
            *guard = 2;
        }
        assert_eq!(*lock_recover(&mutex), 2);

        let lock = RwLock::new(3);
        {
            let mut guard = write_recover(&lock);
            *guard = 4;
        }
        assert_eq!(*read_recover(&lock), 4);
    }

    // 覆盖：持锁线程 panic 中毒后，加锁仍能恢复并读写内部数据。
    #[test]
    fn recovers_guard_after_poisoning() {
        let mutex = std::sync::Arc::new(Mutex::new(1));
        let mutex_for_thread = std::sync::Arc::clone(&mutex);
        let poisoning = std::thread::spawn(move || {
            let _guard = mutex_for_thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            panic!("poison the mutex");
        });
        assert!(poisoning.join().is_err());
        assert_eq!(*lock_recover(&mutex), 1);
        *lock_recover(&mutex) = 2;
        assert_eq!(*lock_recover(&mutex), 2);

        let lock = std::sync::Arc::new(RwLock::new(5));
        let lock_for_thread = std::sync::Arc::clone(&lock);
        let poisoning = std::thread::spawn(move || {
            let mut guard = lock_for_thread
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = 6;
            panic!("poison the rwlock");
        });
        assert!(poisoning.join().is_err());
        assert_eq!(*read_recover(&lock), 6);
    }
}
