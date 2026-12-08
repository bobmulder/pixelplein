//! Finding running Plekken, and starting them on demand.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use pixelplein_protocol::{ErrorCode, RoomId};
use pixelplein_world::RoomLayout;

use crate::plein::room_def;
use crate::room::{self, RoomHandle, RoomTiming};

/// All running Plek actors by id. Cloning shares the same registry.
#[derive(Debug, Clone)]
pub struct RoomRegistry {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    rooms: DashMap<RoomId, RoomHandle>,
    timing: RoomTiming,
    next_generation: AtomicU64,
}

impl RoomRegistry {
    pub fn new(timing: RoomTiming) -> Self {
        Self {
            inner: Arc::new(Inner {
                rooms: DashMap::new(),
                timing,
                next_generation: AtomicU64::new(1),
            }),
        }
    }

    /// The handle of a running Plek, starting its actor if it is not
    /// running (or has just stopped).
    pub fn get_or_start(&self, id: RoomId) -> Result<RoomHandle, ErrorCode> {
        match self.inner.rooms.entry(id) {
            Entry::Occupied(entry) if !entry.get().is_closed() => Ok(entry.get().clone()),
            entry => {
                let def = room_def(id).ok_or(ErrorCode::RoomNotFound)?;
                let layout = RoomLayout::parse(def.layout).map_err(|err| {
                    tracing::error!(room_id = %id, %err, "plattegrond ongeldig");
                    ErrorCode::Internal
                })?;
                let generation = self.inner.next_generation.fetch_add(1, Ordering::Relaxed);
                let handle = room::spawn(
                    def.info,
                    def.layout,
                    layout,
                    def.spul,
                    self.inner.timing,
                    generation,
                    self.clone(),
                );
                match entry {
                    Entry::Occupied(mut e) => {
                        e.insert(handle.clone());
                    }
                    Entry::Vacant(e) => {
                        e.insert(handle.clone());
                    }
                }
                Ok(handle)
            }
        }
    }

    /// Removes a stopped actor, unless a newer one has taken its place.
    pub(crate) fn remove(&self, id: RoomId, generation: u64) {
        self.inner
            .rooms
            .remove_if(&id, |_, handle| handle.generation() == generation);
    }

    /// Number of running Plekken.
    pub fn running(&self) -> usize {
        self.inner.rooms.len()
    }
}
