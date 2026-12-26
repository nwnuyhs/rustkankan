//! 后台加载。只处理界面当前需要的图片，翻页后旧任务自动作废。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Default)]
struct Queue {
    wanted: Vec<PathBuf>,
    running: HashSet<PathBuf>,
    closed: bool,
}

pub struct Loader<T> {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    rx: Receiver<(PathBuf, T)>,
    done: HashMap<PathBuf, T>,
}

impl<T: Send + 'static> Loader<T> {
    pub fn new(
        threads: usize,
        work: impl Fn(&Path) -> T + Send + Sync + 'static,
        failed: impl Fn() -> T + Send + Sync + 'static,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let (tx, rx) = channel();
        let shared = Arc::new((work, failed, wake));
        for _ in 0..threads {
            let (queue, tx, shared) = (queue.clone(), Sender::clone(&tx), shared.clone());
            std::thread::spawn(move || {
                loop {
                    let path = {
                        let (lock, cond) = &*queue;
                        let mut q = lock.lock().unwrap();
                        loop {
                            if q.closed {
                                return;
                            }
                            if !q.wanted.is_empty() {
                                break;
                            }
                            q = cond.wait(q).unwrap();
                        }
                        let path = q.wanted.remove(0);
                        q.running.insert(path.clone());
                        path
                    };
                    // 个别损坏图片可能让解码库崩溃，不能连累整个程序
                    let run = std::panic::AssertUnwindSafe(|| (shared.0)(&path));
                    let out = std::panic::catch_unwind(run).unwrap_or_else(|_| (shared.1)());
                    if tx.send((path, out)).is_err() {
                        return;
                    }
                    (shared.2)();
                }
            });
        }
        Self {
            queue,
            rx,
            done: HashMap::new(),
        }
    }

    /// 设定需要的图片（按优先级），并丢弃不在 `keep` 范围内的结果。
    pub fn want(&mut self, wanted: &[PathBuf], keep: impl Fn(&Path) -> bool) {
        let (lock, cond) = &*self.queue;
        let mut q = lock.lock().unwrap();
        while let Ok((path, value)) = self.rx.try_recv() {
            q.running.remove(&path);
            self.done.insert(path, value);
        }
        self.done.retain(|p, _| keep(p));
        q.wanted = wanted
            .iter()
            .filter(|p| !self.done.contains_key(*p) && !q.running.contains(*p))
            .cloned()
            .collect();
        if !q.wanted.is_empty() {
            cond.notify_all();
        }
    }

    pub fn get(&self, path: &Path) -> Option<&T> {
        self.done.get(path)
    }

    pub fn get_mut(&mut self, path: &Path) -> Option<&mut T> {
        self.done.get_mut(path)
    }

    /// 文件内容变了，下次重新加载。
    pub fn forget(&mut self, path: &Path) {
        self.done.remove(path);
    }

    pub fn forget_all(&mut self) {
        self.done.clear();
    }
}

impl<T> Drop for Loader<T> {
    fn drop(&mut self) {
        if let Ok(mut q) = self.queue.0.lock() {
            q.closed = true;
        }
        self.queue.1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn loads_survives_panic_and_drops_unneeded() {
        let mut l = Loader::new(
            2,
            |p| {
                if p.ends_with("bad") {
                    panic!("测试")
                } else {
                    1
                }
            },
            || -1,
            || {},
        );
        let paths: Vec<PathBuf> = ["a", "bad", "c"].iter().map(PathBuf::from).collect();
        let start = Instant::now();
        while paths.iter().any(|p| l.get(p).is_none()) {
            assert!(start.elapsed() < Duration::from_secs(10));
            l.want(&paths, |_| true);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(l.get(&paths[1]), Some(&-1));
        assert_eq!(l.get(&paths[2]), Some(&1));
        l.want(&[], |p| p == paths[0]);
        assert!(l.get(&paths[0]).is_some() && l.get(&paths[2]).is_none());
    }
}
