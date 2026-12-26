//! Session-only FIFO. The driver calls start_next until it returns None after
//! submissions, completions, retries and changes to the concurrency limit.
use crate::{config::MAX_JOBS, engine::Cancellation};
use std::collections::VecDeque;

pub type Id = u64;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Pending,
    Running,
    Stopping,
    Saved,
    Failed,
    Cancelled,
}
impl State {
    pub fn finished(self) -> bool {
        matches!(self, Self::Saved | Self::Failed | Self::Cancelled)
    }
}
struct Entry<T> {
    id: Id,
    value: T,
    state: State,
    cancel: Cancellation,
}

pub struct Queue<T> {
    entries: VecDeque<Entry<T>>,
    limit: usize,
    last: Id,
}
impl<T: Clone> Queue<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            limit: limit.clamp(1, MAX_JOBS),
            last: 0,
        }
    }
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.clamp(1, MAX_JOBS)
    }
    pub fn push(&mut self, value: T) -> Id {
        self.last += 1;
        self.entries.push_back(Entry {
            id: self.last,
            value,
            state: State::Pending,
            cancel: Cancellation::default(),
        });
        self.last
    }
    pub fn state(&self, id: Id) -> Option<State> {
        self.entries.iter().find(|e| e.id == id).map(|e| e.state)
    }
    pub fn unfinished(&self) -> usize {
        self.entries.iter().filter(|e| !e.state.finished()).count()
    }
    pub fn start_next(&mut self) -> Option<(Id, T, Cancellation)> {
        if self
            .entries
            .iter()
            .filter(|e| matches!(e.state, State::Running | State::Stopping))
            .count()
            >= self.limit
        {
            return None;
        }
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.state == State::Pending)?;
        entry.state = State::Running;
        Some((entry.id, entry.value.clone(), entry.cancel.clone()))
    }
    pub fn cancel(&mut self, id: Id) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.cancel()
        }
    }
    pub fn cancel_all(&mut self) {
        for e in &mut self.entries {
            e.cancel()
        }
    }
    /// A successful publication wins a race with late cancellation.
    pub fn complete(&mut self, id: Id, saved: bool) {
        if let Some(e) = self
            .entries
            .iter_mut()
            .find(|e| e.id == id && matches!(e.state, State::Running | State::Stopping))
        {
            e.state = if saved {
                State::Saved
            } else if e.state == State::Stopping {
                State::Cancelled
            } else {
                State::Failed
            }
        }
    }
    pub fn retry(&mut self, id: Id) -> bool {
        let Some(index) = self
            .entries
            .iter()
            .position(|e| e.id == id && matches!(e.state, State::Failed | State::Cancelled))
        else {
            return false;
        };
        let mut entry = self.entries.remove(index).unwrap();
        entry.state = State::Pending;
        entry.cancel = Cancellation::default();
        self.entries.push_back(entry);
        true
    }
    pub fn clear_finished(&mut self) {
        self.entries.retain(|e| !e.state.finished())
    }
}
impl<T> Entry<T> {
    fn cancel(&mut self) {
        match self.state {
            State::Pending => self.state = State::Cancelled,
            State::Running => {
                self.state = State::Stopping;
                self.cancel.cancel()
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_retry_fifo_and_cleanup() {
        let mut q = Queue::new(1);
        let mut options = String::from("mp3");
        let a = q.push(options.clone());
        options.clear();
        let b = q.push(options);
        let c = q.push(String::new());
        let (id, _, token) = q.start_next().unwrap();
        assert_eq!(id, a);
        q.cancel(b);
        assert_eq!(q.state(b), Some(State::Cancelled));
        q.cancel(a);
        assert!(token.check().is_err());
        assert!(!q.retry(a));
        assert!(q.start_next().is_none());
        q.complete(a, false);
        assert_eq!(q.state(a), Some(State::Cancelled));
        assert!(q.retry(a));
        assert!(q.retry(b));
        assert_eq!(q.start_next().unwrap().0, c);
        q.complete(c, false);
        assert!(q.retry(c));
        let (id, value, fresh) = q.start_next().unwrap();
        assert_eq!((id, value.as_str()), (a, "mp3"));
        assert!(fresh.check().is_ok());
        q.complete(a, true);
        assert!(!q.retry(a));
        q.clear_finished();
        assert_eq!(q.state(a), None);
        assert_eq!(q.unfinished(), 2);
        assert_eq!(q.start_next().unwrap().0, b);
        q.cancel_all();
        assert!(q.start_next().is_none());
        q.complete(b, true);
        assert_eq!(q.state(b), Some(State::Saved));
        assert_eq!(q.unfinished(), 0);
    }
    #[test]
    fn resize_without_preemption() {
        let mut q = Queue::new(usize::MAX);
        for i in 0..MAX_JOBS + 2 {
            q.push(i);
        }
        for i in 0..MAX_JOBS {
            assert_eq!(q.start_next().unwrap().1, i)
        }
        assert!(q.start_next().is_none());
        q.set_limit(0);
        for id in 1..=MAX_JOBS {
            assert!(q.start_next().is_none());
            q.complete(id as Id, false)
        }
        assert!(q.start_next().is_some());
        q.set_limit(2);
        assert!(q.start_next().is_some());
    }
}
