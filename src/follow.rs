//! The stop of a thread that follows a socket of the host: the app keeps a `Handle`, and the thread sends with its
//! `Post`. The drop of the `Handle` shuts the socket that the thread holds, so that a blocked read ends, and the thread
//! sends nothing after the drop.

use std::net::Shutdown;
use std::ops::ControlFlow;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The ID of the next `Handle`.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Whether the `Handle` dropped, and the socket of the thread, so that the drop ends a blocked read.
#[derive(Debug, Default)]
struct Slot {
    stopped: bool,
    socket: Option<UnixStream>,
}

fn lock(slot: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app side of a thread. Its drop stops the thread.
#[derive(Debug)]
pub struct Handle {
    id: u64,
    slot: Arc<Mutex<Slot>>,
}

impl Handle {
    /// The ID that the messages of its thread carry.
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let mut slot = lock(&self.slot);
        slot.stopped = true;

        if let Some(socket) = slot.socket.take() {
            // A socket that does not shut down is closed already.
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

/// The thread side: where the thread sends its messages.
#[derive(Debug)]
pub struct Post<M> {
    id: u64,
    slot: Arc<Mutex<Slot>>,
    sender: Sender<M>,
}

impl<M> Post<M> {
    /// The ID of its `Handle`.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Sends `message`. It breaks after the drop of the `Handle`, or when the app is gone.
    pub fn send(&self, message: M) -> ControlFlow<()> {
        // The lock keeps the drop from coming between the check and the send.
        let slot = lock(&self.slot);

        if slot.stopped || self.sender.send(message).is_err() {
            return ControlFlow::Break(());
        }

        ControlFlow::Continue(())
    }

    /// Keeps `socket` for the drop of the `Handle`. It breaks after the drop.
    pub fn hold(&self, socket: Option<UnixStream>) -> ControlFlow<()> {
        let mut slot = lock(&self.slot);

        if slot.stopped {
            return ControlFlow::Break(());
        }
        slot.socket = socket;

        ControlFlow::Continue(())
    }
}

/// A new `Handle` with a new ID, and the `Post` of its thread, which sends to `sender`.
pub fn pair<M>(sender: Sender<M>) -> (Handle, Post<M>) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let slot = Arc::new(Mutex::new(Slot::default()));

    (
        Handle {
            id,
            slot: Arc::clone(&slot),
        },
        Post { id, slot, sender },
    )
}
