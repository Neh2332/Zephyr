use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Slot<T> = Arc<(Mutex<Option<T>>, Condvar)>;

pub struct Later<T>(Slot<T>);

struct Promise<T: Default>(Slot<T>);

impl<T> Clone for Later<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Default> Promise<T> {
    fn keep(&self, value: T) {
        let mut held = self.0.0.lock().unwrap_or_else(|held| held.into_inner());
        held.get_or_insert(value);
        self.0.1.notify_all();
    }
}

impl<T: Default> Drop for Promise<T> {
    fn drop(&mut self) {
        self.keep(T::default());
    }
}

impl<T: Clone> Later<T> {
    pub fn ready(value: T) -> Self {
        Self(Arc::new((Mutex::new(Some(value)), Condvar::new())))
    }

    pub fn never() -> Self {
        Self(Arc::new((Mutex::new(None), Condvar::new())))
    }

    pub fn done(&self) -> bool {
        self.0.0.lock().unwrap_or_else(|held| held.into_inner()).is_some()
    }

    pub fn within(&self, longest: Duration) -> Option<T> {
        let end = Instant::now() + longest;
        let mut held = self.0.0.lock().unwrap_or_else(|held| held.into_inner());
        while held.is_none() {
            let left = end.checked_duration_since(Instant::now())?;
            held = self.0.1.wait_timeout(held, left).unwrap_or_else(|held| held.into_inner()).0;
        }
        held.clone()
    }

    pub fn get(&self) -> T {
        let mut held = self.0.0.lock().unwrap_or_else(|held| held.into_inner());
        while held.is_none() {
            held = self.0.1.wait(held).unwrap_or_else(|held| held.into_inner());
        }
        held.clone().unwrap()
    }
}

type Task = Box<dyn FnOnce() + Send>;

pub struct Worker(Sender<Task>);

impl Worker {
    pub fn new(name: &str) -> Self {
        let (sender, tasks) = channel::<Task>();
        std::thread::Builder::new().name(name.into()).spawn(move || {
            for task in tasks {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task));
            }
        }).expect("a thread");
        Self(sender)
    }

    pub fn give<T: Default + Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Later<T> {
        let slot: Slot<T> = Arc::new((Mutex::new(None), Condvar::new()));
        let promise = Promise(slot.clone());
        let _ = self.0.send(Box::new(move || promise.keep(work())));
        Later(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_is_done_in_order_and_a_crash_never_blocks() {
        let worker = Worker::new("test");
        let slow = worker.give(|| {
            std::thread::sleep(Duration::from_millis(60));
            "slow".to_string()
        });
        let crashed: Later<String> = worker.give(|| panic!("on purpose"));
        let after = worker.give(|| 7);
        assert!(!slow.done() && slow.within(Duration::from_millis(5)).is_none());
        assert_eq!((slow.get().as_str(), crashed.get().as_str(), after.get()), ("slow", "", 7));
    }
}
