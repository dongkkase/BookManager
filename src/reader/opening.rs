//! Only the owner keeps a strong reference. Waiting for file I/O must
//! not keep a closed window or a superseded open request alive.
use std::sync::{Arc,Weak};

#[derive(Default)]
pub(crate) struct OpenRequests(Arc<()>);

#[derive(Clone)]
pub(crate) struct Request(Weak<()>);

impl OpenRequests {
    pub(crate) fn current(&self)->Request {Request(Arc::downgrade(&self.0))}

    pub(crate) fn cancel(&mut self) {self.0=Arc::new(());}

    pub(crate) fn begin(&mut self)->Request {
        self.cancel();
        self.current()
    }
}

impl Request {
    pub(crate) fn cancelled(&self)->bool {self.0.strong_count()==0}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_escape_and_window_release_retire_only_the_old_request() {
        let mut requests=OpenRequests::default();
        let pending_drop=requests.current();
        let first=requests.begin();
        let background=first.clone();
        assert!(pending_drop.cancelled());
        assert!(!first.cancelled() && !background.cancelled());
        let second=requests.begin();
        assert!(first.cancelled() && background.cancelled());
        assert!(!second.cancelled());
        requests.cancel();
        assert!(second.cancelled());
        let third=requests.begin();
        drop(requests);
        assert!(third.cancelled());
    }
}
