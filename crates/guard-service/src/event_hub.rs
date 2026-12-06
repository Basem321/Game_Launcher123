use radial_ipc::GuardEventEnvelope;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

type SubscriberList = Arc<Mutex<Vec<(u64, Sender<GuardEventEnvelope>)>>>;

#[derive(Clone, Default)]
pub(crate) struct EventHub {
    subscribers: SubscriberList,
    next_id: Arc<AtomicU64>,
}

impl EventHub {
    pub(crate) fn subscribe(&self) -> (u64, Receiver<GuardEventEnvelope>) {
        let (sender, receiver) = mpsc::channel();
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.subscribers.lock().unwrap().push((id, sender));
        (id, receiver)
    }

    pub(crate) fn unsubscribe(&self, id: u64) {
        self.subscribers
            .lock()
            .unwrap()
            .retain(|(existing, _)| *existing != id);
    }

    pub(crate) fn subscriber_count(&self) -> usize {
        self.subscribers.lock().unwrap().len()
    }

    pub(crate) fn publish(&self, event: GuardEventEnvelope) {
        self.subscribers
            .lock()
            .unwrap()
            .retain(|(_, subscriber)| subscriber.send(event.clone()).is_ok());
    }
}
