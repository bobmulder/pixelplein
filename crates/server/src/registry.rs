//! Finding running Plekken, and starting them on demand.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dashmap::DashMap;
use dashmap::mapref::entry::Entry;
use pixelplein_protocol::{ErrorCode, RoomId};
use pixelplein_world::RoomLayout;

use crate::automod::Automod;
use crate::db::Db;
use crate::flags::Flags;
use crate::plein::{RoomDef, builtin_room, stored_room};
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
    /// Automatic mutes, which hold in every Plek.
    automod: Automod,
    /// Welke functies aan staan; voor de hele server.
    flags: Flags,
}

impl RoomRegistry {
    pub fn new(timing: RoomTiming) -> Self {
        Self {
            inner: Arc::new(Inner {
                rooms: DashMap::new(),
                timing,
                next_generation: AtomicU64::new(1),
                automod: Automod::default(),
                flags: Flags::default(),
            }),
        }
    }

    /// Strikes and automatic mutes, shared by every Plek and session.
    pub fn automod(&self) -> &Automod {
        &self.inner.automod
    }

    /// Welke functies aan staan, gedeeld door elke Plek en sessie.
    pub fn flags(&self) -> &Flags {
        &self.inner.flags
    }

    /// The handle of a running Plek, if it runs.
    pub fn running_handle(&self, id: RoomId) -> Option<RoomHandle> {
        self.inner
            .rooms
            .get(&id)
            .filter(|h| !h.is_closed())
            .map(|h| h.clone())
    }

    /// The handle of a running Plek, starting its actor if it is not
    /// running (or has just stopped). Players' Plekken come from `db`.
    pub async fn get_or_start(&self, id: RoomId, db: &Db) -> Result<RoomHandle, ErrorCode> {
        if let Some(handle) = self.running_handle(id) {
            return Ok(handle);
        }
        let def = match builtin_room(id) {
            Some(def) => def,
            None => {
                let loaded = db
                    .load_room(id)
                    .await
                    .map_err(|err| {
                        tracing::error!(room_id = %id, %err, "plek laden mislukt");
                        ErrorCode::Internal
                    })?
                    .ok_or(ErrorCode::RoomNotFound)?;
                stored_room(loaded).ok_or_else(|| {
                    tracing::error!(room_id = %id, "plattegrond onbekend");
                    ErrorCode::Internal
                })?
            }
        };
        // Someone else may have started it while we were loading.
        match self.inner.rooms.entry(id) {
            Entry::Occupied(entry) if !entry.get().is_closed() => Ok(entry.get().clone()),
            Entry::Occupied(mut entry) => {
                let handle = self.start(def, db)?;
                entry.insert(handle.clone());
                Ok(handle)
            }
            Entry::Vacant(entry) => {
                let handle = self.start(def, db)?;
                entry.insert(handle.clone());
                Ok(handle)
            }
        }
    }

    fn start(&self, def: RoomDef, db: &Db) -> Result<RoomHandle, ErrorCode> {
        let layout = RoomLayout::parse_with_islands(&def.layout).map_err(|err| {
            tracing::error!(room_id = %def.info.id, %err, "plattegrond ongeldig");
            ErrorCode::Internal
        })?;
        let generation = self.inner.next_generation.fetch_add(1, Ordering::Relaxed);
        Ok(room::spawn(
            def,
            layout,
            db.clone(),
            self.inner.timing,
            generation,
            self.clone(),
        ))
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

    /// Visitors in a Plek right now; 0 if it does not run.
    pub fn users(&self, id: RoomId) -> u16 {
        self.running_handle(id).map_or(0, |h| h.users())
    }

    /// Running Plekken with visitors, busiest first.
    pub fn busiest(&self) -> Vec<(RoomId, u16)> {
        let mut rooms: Vec<(RoomId, u16)> = self
            .inner
            .rooms
            .iter()
            .filter(|h| !h.is_closed())
            .map(|h| (*h.key(), h.users()))
            .filter(|&(_, users)| users > 0)
            .collect();
        rooms.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        rooms
    }
}
