//! The Plek actor: one tokio task per active Plek that owns its state.
//!
//! Nobody else touches a Plek's [`Room`]. Sessions send [`RoomCmd`]s to the
//! actor's inbox; the actor answers through each member's outbox. Every
//! tick (500 ms) it moves walking avatars and sends all steps in one
//! [`ServerMsg::AvatarMoves`].

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use pixelplein_protocol::{
    Appearance, AvatarId, AvatarState, AvatarStep, Catalogue, ChatMode, Direction, DoorMode,
    ErrorCode, GestureKind, ItemId, ItemState, RoomInfo, RoomSettings, ServerMsg, TilePos, UserId,
    UserInfo,
};
use pixelplein_world::{PlaceError, Room, RoomLayout, Step};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior};

use crate::db::Db;
use crate::plein::{Access, Entry, RoomDef};
use crate::registry::RoomRegistry;

/// Messages one member's outbox can hold. A client that falls this far
/// behind is dropped from the Plek, so one slow connection never slows the
/// Plek down.
pub const OUTBOX_CAPACITY: usize = 256;

/// Commands a Plek's inbox can hold.
const INBOX_CAPACITY: usize = 1024;

/// Most items in one Plek.
pub const MAX_ITEMS: usize = 200;

/// The built-in catalogue of spul, read once.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::builtin)
}

/// Where the actor sends messages for one member.
pub type Outbox = mpsc::Sender<ServerMsg>;

/// Timing of Plek actors.
#[derive(Debug, Clone, Copy)]
pub struct RoomTiming {
    /// Time between two simulation steps.
    pub tick: Duration,
    /// How long an empty Plek keeps running before it stops.
    pub idle_timeout: Duration,
}

impl Default for RoomTiming {
    fn default() -> Self {
        Self {
            tick: Duration::from_millis(500),
            idle_timeout: Duration::from_secs(60),
        }
    }
}

/// A request to a Plek actor.
#[derive(Debug)]
pub enum RoomCmd {
    /// Enter the Plek. The actor sends the snapshot to `out` and answers
    /// with the new avatar's id, or with why the player cannot enter.
    Join {
        user: UserInfo,
        appearance: Appearance,
        out: Outbox,
        reply: oneshot::Sender<Result<AvatarId, ErrorCode>>,
    },
    Leave {
        avatar: AvatarId,
    },
    WalkTo {
        avatar: AvatarId,
        pos: TilePos,
    },
    /// `text` has been checked by the session already.
    Chat {
        avatar: AvatarId,
        text: String,
        mode: ChatMode,
    },
    Gesture {
        avatar: AvatarId,
        kind: GestureKind,
    },
    /// `appearance` has been checked by the session already.
    SetAppearance {
        avatar: AvatarId,
        appearance: Appearance,
    },
    PlaceItem {
        avatar: AvatarId,
        def: String,
        pos: TilePos,
        rot: u8,
    },
    MoveItem {
        avatar: AvatarId,
        id: ItemId,
        pos: TilePos,
        rot: u8,
    },
    RotateItem {
        avatar: AvatarId,
        id: ItemId,
    },
    PickupItem {
        avatar: AvatarId,
        id: ItemId,
    },
    /// New settings from the owner, checked by the session already.
    /// `password_hash` is the hash of a new password, if one came.
    UpdateSettings {
        avatar: AvatarId,
        settings: RoomSettings,
        password_hash: Option<String>,
    },
    /// The owner gives (`give`) or takes building rights.
    SetRights {
        avatar: AvatarId,
        user: UserId,
        name: String,
        give: bool,
    },
}

/// The Plek actor stopped; look it up in the registry again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomGone;

/// What sessions may read of a Plek without asking its actor.
#[derive(Debug, Default)]
struct Shared {
    users: AtomicU16,
    access: RwLock<Access>,
}

/// A cheap, cloneable way to reach a running Plek actor.
#[derive(Debug, Clone)]
pub struct RoomHandle {
    generation: u64,
    tx: mpsc::Sender<RoomCmd>,
    shared: Arc<Shared>,
}

impl RoomHandle {
    /// Visitors right now.
    pub fn users(&self) -> u16 {
        self.shared.users.load(Ordering::Relaxed)
    }

    /// What it takes for `user` to get through the door.
    pub fn entry(&self, user: UserId) -> Entry {
        self.shared
            .access
            .read()
            .map_or(Entry::Locked, |access| access.entry(user))
    }

    /// Unique per started actor, so a stopping actor only removes itself
    /// from the registry and never its successor.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the actor has stopped taking commands.
    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }

    pub async fn send(&self, cmd: RoomCmd) -> Result<(), RoomGone> {
        self.tx.send(cmd).await.map_err(|_| RoomGone)
    }

    /// Enters the Plek; see [`RoomCmd::Join`].
    pub async fn join(
        &self,
        user: UserInfo,
        appearance: Appearance,
        out: Outbox,
    ) -> Result<Result<AvatarId, ErrorCode>, RoomGone> {
        let (reply, answer) = oneshot::channel();
        self.send(RoomCmd::Join {
            user,
            appearance,
            out,
            reply,
        })
        .await?;
        answer.await.map_err(|_| RoomGone)
    }
}

/// Item ids for spul that is not (yet) in the database: far above the ids
/// the database hands out.
const LOCAL_ITEM_IDS: u64 = 1 << 62;

/// Starts the actor for a Plek and returns its handle. A stored Plek keeps
/// its spul in `db`.
pub fn spawn(
    def: RoomDef,
    layout: RoomLayout,
    db: Db,
    timing: RoomTiming,
    generation: u64,
    registry: RoomRegistry,
) -> RoomHandle {
    let (tx, rx) = mpsc::channel(INBOX_CAPACITY);
    let shared = Arc::new(Shared {
        users: AtomicU16::new(0),
        access: RwLock::new(def.access),
    });
    let mut actor = RoomActor {
        info: def.info,
        layout_text: def.layout,
        room: Room::new(layout),
        members: BTreeMap::new(),
        next_avatar: 1,
        items: BTreeMap::new(),
        next_item: LOCAL_ITEM_IDS,
        shared: shared.clone(),
        store: def.stored.then_some(db),
    };
    for item in def.spul {
        let id = item.id.unwrap_or_else(|| actor.local_id());
        if let Err(err) = actor.put_item(id, &item.def, item.pos, item.rot) {
            tracing::error!(room_id = %actor.info.id, def = item.def, pos = ?item.pos, %err, "beginspul past niet");
        }
    }
    tokio::spawn(actor.run(rx, timing, generation, registry));
    RoomHandle {
        generation,
        tx,
        shared,
    }
}

struct Member {
    user: UserInfo,
    appearance: Appearance,
    dir: Direction,
    gesture: Option<GestureKind>,
    /// Sitting because it stands on a seat, not because it chose to.
    on_seat: bool,
    out: Outbox,
}

struct RoomActor {
    info: RoomInfo,
    layout_text: String,
    room: Room<AvatarId>,
    members: BTreeMap<AvatarId, Member>,
    next_avatar: u32,
    /// Catalogue key of every placed item, by item id.
    items: BTreeMap<u64, String>,
    next_item: u64,
    shared: Arc<Shared>,
    /// Where the spul of a player's Plek is kept.
    store: Option<Db>,
}

impl RoomActor {
    async fn run(
        mut self,
        mut rx: mpsc::Receiver<RoomCmd>,
        timing: RoomTiming,
        generation: u64,
        registry: RoomRegistry,
    ) {
        let room_id = self.info.id;
        tracing::info!(%room_id, "plek gestart");
        let mut ticker = tokio::time::interval(timing.tick);
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut empty_since = Some(Instant::now());

        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd).await,
                    None => break,
                },
                now = ticker.tick() => {
                    self.tick();
                    if !self.members.is_empty() {
                        empty_since = None;
                    } else if let Some(since) = empty_since {
                        if now.duration_since(since) >= timing.idle_timeout {
                            break;
                        }
                    } else {
                        empty_since = Some(now);
                    }
                }
            }
        }

        // Stop taking commands first, then leave the registry. A command
        // still in the inbox is dropped with its reply channel, so the
        // sender looks the Plek up again and starts a fresh actor.
        rx.close();
        registry.remove(room_id, generation);
        tracing::info!(%room_id, "plek gestopt");
    }

    async fn handle(&mut self, cmd: RoomCmd) {
        match cmd {
            RoomCmd::Join {
                user,
                appearance,
                out,
                reply,
            } => {
                let result = self.join(user, appearance, out);
                // The session may have gone away meanwhile; then the
                // avatar leaves again when its outbox turns out closed.
                let _ = reply.send(result);
            }
            RoomCmd::Leave { avatar } => self.leave(avatar),
            RoomCmd::WalkTo { avatar, pos } => self.walk_to(avatar, pos),
            RoomCmd::Chat { avatar, text, mode } => self.chat(avatar, text, mode),
            RoomCmd::Gesture { avatar, kind } => self.gesture(avatar, kind),
            RoomCmd::SetAppearance { avatar, appearance } => {
                self.set_appearance(avatar, appearance);
            }
            RoomCmd::PlaceItem {
                avatar,
                def,
                pos,
                rot,
            } => self.place_item(avatar, &def, pos, rot).await,
            RoomCmd::MoveItem {
                avatar,
                id,
                pos,
                rot,
            } => self.move_item(avatar, id, Some((pos, rot))).await,
            RoomCmd::RotateItem { avatar, id } => self.move_item(avatar, id, None).await,
            RoomCmd::PickupItem { avatar, id } => self.pickup_item(avatar, id).await,
            RoomCmd::UpdateSettings {
                avatar,
                settings,
                password_hash,
            } => self.update_settings(avatar, settings, password_hash).await,
            RoomCmd::SetRights {
                avatar,
                user,
                name,
                give,
            } => self.set_rights(avatar, user, name, give).await,
        }
    }

    fn local_id(&mut self) -> u64 {
        let id = self.next_item;
        self.next_item += 1;
        id
    }

    fn access(&self) -> Access {
        self.shared
            .access
            .read()
            .map(|a| a.clone())
            .unwrap_or_default()
    }

    fn change_access(&self, change: impl FnOnce(&mut Access)) {
        if let Ok(mut access) = self.shared.access.write() {
            change(&mut access);
        }
    }

    /// The Plek as `user` sees it.
    fn info_for(&self, user: UserId) -> RoomInfo {
        let access = self.access();
        RoomInfo {
            may_build: access.may_build(user),
            is_owner: access.is_owner(user),
            ..self.info.clone()
        }
    }

    fn owner_of(&self, avatar: AvatarId) -> bool {
        self.members
            .get(&avatar)
            .is_some_and(|m| self.access().is_owner(m.user.id))
    }

    /// Puts a new item `id` down.
    fn put_item(&mut self, id: u64, def: &str, pos: TilePos, rot: u8) -> Result<(), PlaceError> {
        let def = catalogue().get(def).ok_or(PlaceError::Unknown)?;
        self.room.place_item(id, def.shape(), pos, rot)?;
        self.items.insert(id, def.key.clone());
        Ok(())
    }

    fn item_state(&self, id: u64) -> Option<ItemState> {
        let item = self.room.furniture().get(id)?;
        Some(ItemState {
            id: ItemId(id),
            def: self.items.get(&id)?.clone(),
            pos: item.pos,
            z: item.z,
            rot: item.rot,
        })
    }

    /// Whether `avatar` may change the spul here; tells them if not.
    fn may_build(&mut self, avatar: AvatarId) -> bool {
        let Some(member) = self.members.get(&avatar) else {
            return false;
        };
        if !self.access().may_build(member.user.id) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                "Je mag in deze plek geen spul neerzetten.".to_owned(),
            );
            return false;
        }
        true
    }

    async fn place_item(&mut self, avatar: AvatarId, def: &str, pos: TilePos, rot: u8) {
        if !self.may_build(avatar) {
            return;
        }
        if self.items.len() >= MAX_ITEMS {
            self.send_error(
                avatar,
                ErrorCode::BadPlacement,
                format!("Er kan niet meer dan {MAX_ITEMS} spullen in een plek."),
            );
            return;
        }
        let id = self.local_id();
        if let Err(err) = self.put_item(id, def, pos, rot) {
            self.placement_error(avatar, err);
            return;
        }
        let Some(mut item) = self.item_state(id) else {
            return;
        };
        if let Some(db) = &self.store {
            // Kept in the database first, under the id it hands out.
            let owner = self
                .members
                .get(&avatar)
                .filter(|m| !m.user.guest)
                .map(|m| m.user.id);
            let saved = db
                .insert_item(self.info.id, owner, &item.def, item.pos, item.z, item.rot)
                .await;
            match saved {
                Ok(stored) if self.room.rename_item(id, stored) => {
                    self.items.remove(&id);
                    self.items.insert(stored, item.def.clone());
                    item.id = ItemId(stored);
                }
                outcome => {
                    if let Err(err) = outcome {
                        tracing::error!(room_id = %self.info.id, %err, "spul opslaan mislukt");
                    }
                    let _ = self.room.remove_item(id);
                    self.items.remove(&id);
                    self.send_error(
                        avatar,
                        ErrorCode::Internal,
                        "Het spul kon niet bewaard worden. Probeer het opnieuw.".to_owned(),
                    );
                    return;
                }
            }
        }
        self.broadcast(&ServerMsg::ItemPlaced { item });
    }

    /// Moves an item, or turns it a quarter in place when `to` is `None`.
    async fn move_item(&mut self, avatar: AvatarId, id: ItemId, to: Option<(TilePos, u8)>) {
        if !self.may_build(avatar) {
            return;
        }
        let Some(item) = self.room.furniture().get(id.0).copied() else {
            self.placement_error(avatar, PlaceError::Unknown);
            return;
        };
        let (pos, rot) = to.unwrap_or((item.pos, (item.rot + 2) % 8));
        match self.room.move_item(id.0, pos, rot) {
            Ok(_) => {
                if let Some(item) = self.item_state(id.0) {
                    if let Some(db) = &self.store
                        && let Err(err) = db.move_item(id.0, item.pos, item.z, item.rot).await
                    {
                        tracing::error!(room_id = %self.info.id, %err, "spul opslaan mislukt");
                    }
                    self.broadcast(&ServerMsg::ItemMoved { item });
                }
                self.update_seated();
            }
            Err(err) => self.placement_error(avatar, err),
        }
    }

    async fn pickup_item(&mut self, avatar: AvatarId, id: ItemId) {
        if !self.may_build(avatar) {
            return;
        }
        match self.room.remove_item(id.0) {
            Ok(_) => {
                self.items.remove(&id.0);
                if let Some(db) = &self.store
                    && let Err(err) = db.delete_item(id.0).await
                {
                    tracing::error!(room_id = %self.info.id, %err, "spul opslaan mislukt");
                }
                self.broadcast(&ServerMsg::ItemRemoved { id });
                self.update_seated();
            }
            Err(err) => self.placement_error(avatar, err),
        }
    }

    fn placement_error(&mut self, avatar: AvatarId, err: PlaceError) {
        let text = pixelplein_protocol::place_error_text(err);
        self.send_error(avatar, ErrorCode::BadPlacement, text.to_owned());
    }

    /// Starts sitting for avatars that stand still on a seat, and ends it
    /// for those whose seat went away.
    fn update_seated(&mut self) {
        let mut changes = Vec::new();
        for (&id, member) in &mut self.members {
            let seat = self
                .room
                .avatar(id)
                .filter(|a| !a.is_walking())
                .and_then(|a| self.room.floor().seat(a.pos()).copied());
            match seat {
                Some(seat) => {
                    let dir = Direction::from_rotation(seat.rot);
                    if member.gesture != Some(GestureKind::Sit) || member.dir != dir {
                        member.gesture = Some(GestureKind::Sit);
                        member.dir = dir;
                        changes.push((id, Some(GestureKind::Sit)));
                    }
                    member.on_seat = true;
                }
                None if member.on_seat => {
                    member.on_seat = false;
                    if member.gesture == Some(GestureKind::Sit) {
                        member.gesture = None;
                        changes.push((id, None));
                    }
                }
                None => {}
            }
        }
        for (id, kind) in changes {
            self.broadcast(&ServerMsg::AvatarGesture { id, kind });
        }
    }

    fn join(
        &mut self,
        user: UserInfo,
        appearance: Appearance,
        out: Outbox,
    ) -> Result<AvatarId, ErrorCode> {
        if self.members.len() >= usize::from(self.info.max_users) {
            return Err(ErrorCode::RoomFull);
        }
        let id = AvatarId(self.next_avatar);
        self.next_avatar = self.next_avatar.wrapping_add(1).max(1);
        if self.room.add_avatar(id).is_err() {
            return Err(ErrorCode::Internal);
        }
        self.members.insert(
            id,
            Member {
                user,
                appearance,
                dir: Direction::default(),
                gesture: None,
                on_seat: false,
                out,
            },
        );

        let avatars = self
            .members
            .keys()
            .filter_map(|&a| self.avatar_state(a))
            .collect();
        let user_id = self.members.get(&id).map(|m| m.user.id).unwrap_or_default();
        let snapshot = ServerMsg::RoomSnapshot {
            room: self.info_for(user_id),
            layout: self.layout_text.clone(),
            avatars,
            items: self
                .items
                .keys()
                .filter_map(|&i| self.item_state(i))
                .collect(),
        };
        self.send_to(id, snapshot);
        if self.access().is_owner(user_id) {
            let names = self.rights_names();
            self.send_to(id, ServerMsg::RoomRights { names });
        }
        if let Some(avatar) = self.avatar_state(id) {
            self.broadcast_except(id, &ServerMsg::AvatarJoined { avatar });
        }
        self.count_users();
        tracing::debug!(room_id = %self.info.id, avatar = %id, "binnengekomen");
        Ok(id)
    }

    fn leave(&mut self, id: AvatarId) {
        if self.members.remove(&id).is_none() {
            return;
        }
        self.room.remove_avatar(id);
        self.count_users();
        self.broadcast(&ServerMsg::AvatarLeft { id });
        tracing::debug!(room_id = %self.info.id, avatar = %id, "vertrokken");
    }

    fn walk_to(&mut self, id: AvatarId, pos: TilePos) {
        if !self.members.contains_key(&id) {
            return;
        }
        if !self.room.layout().is_tile(pos) || self.room.walk_to(id, pos).is_err() {
            self.send_error(
                id,
                ErrorCode::BadTile,
                "Daar kun je niet naartoe lopen.".to_owned(),
            );
            return;
        }
        // Walking ends sitting or dancing.
        let ended = self.members.get_mut(&id).is_some_and(|m| {
            m.on_seat = false;
            m.gesture.take().is_some()
        });
        if ended {
            self.broadcast(&ServerMsg::AvatarGesture { id, kind: None });
        }
    }

    fn count_users(&self) {
        let users = u16::try_from(self.members.len()).unwrap_or(u16::MAX);
        self.shared.users.store(users, Ordering::Relaxed);
    }

    fn rights_names(&self) -> Vec<String> {
        self.access().rights.into_values().collect()
    }

    /// Tells every member how the Plek looks to them now.
    fn send_room_updates(&mut self, only: Option<UserId>) {
        let updates: Vec<(AvatarId, RoomInfo)> = self
            .members
            .iter()
            .filter(|(_, m)| only.is_none_or(|u| m.user.id == u))
            .map(|(&id, m)| (id, self.info_for(m.user.id)))
            .collect();
        for (id, room) in updates {
            self.send_to(id, ServerMsg::RoomUpdated { room });
        }
    }

    async fn update_settings(
        &mut self,
        avatar: AvatarId,
        settings: RoomSettings,
        password_hash: Option<String>,
    ) {
        if !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                "Alleen de eigenaar kan deze plek aanpassen.".to_owned(),
            );
            return;
        }
        let has_password = password_hash.is_some() || self.access().password_hash.is_some();
        if settings.door == DoorMode::Password && !has_password {
            self.send_error(
                avatar,
                ErrorCode::BadSettings,
                "Kies een wachtwoord voor de deur.".to_owned(),
            );
            return;
        }
        let Some(db) = self.store.clone() else {
            return;
        };
        if let Err(err) = db
            .save_room_settings(self.info.id, &settings, password_hash.as_deref())
            .await
        {
            tracing::error!(room_id = %self.info.id, %err, "instellingen opslaan mislukt");
            self.send_error(
                avatar,
                ErrorCode::Internal,
                "De instellingen konden niet bewaard worden.".to_owned(),
            );
            return;
        }
        self.info.name = settings.name;
        self.info.description = settings.description;
        self.info.door = settings.door;
        self.info.max_users = settings.max_users;
        self.info.wall = settings.wall;
        self.info.floor = settings.floor;
        self.change_access(|access| {
            access.door = settings.door;
            if let Some(hash) = password_hash {
                access.password_hash = Some(hash);
            }
        });
        self.send_room_updates(None);
    }

    async fn set_rights(&mut self, avatar: AvatarId, user: UserId, name: String, give: bool) {
        if !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                "Alleen de eigenaar geeft rechten in deze plek.".to_owned(),
            );
            return;
        }
        if self.access().is_owner(user) {
            self.send_error(
                avatar,
                ErrorCode::BadSettings,
                "Je hebt zelf al alle rechten.".to_owned(),
            );
            return;
        }
        let Some(db) = self.store.clone() else {
            return;
        };
        let saved = if give {
            db.give_rights(self.info.id, user).await
        } else {
            db.take_rights(self.info.id, user).await
        };
        if let Err(err) = saved {
            tracing::error!(room_id = %self.info.id, %err, "rechten opslaan mislukt");
            self.send_error(
                avatar,
                ErrorCode::Internal,
                "De rechten konden niet bewaard worden.".to_owned(),
            );
            return;
        }
        self.change_access(|access| {
            if give {
                access.rights.insert(user, name);
            } else {
                access.rights.remove(&user);
            }
        });
        let names = self.rights_names();
        self.send_to(avatar, ServerMsg::RoomRights { names });
        self.send_room_updates(Some(user));
    }

    fn chat(&mut self, from: AvatarId, text: String, mode: ChatMode) {
        if !self.members.contains_key(&from) {
            return;
        }
        let msg = ServerMsg::ChatMessage { from, text, mode };
        match mode {
            ChatMode::Say | ChatMode::Shout => self.broadcast(&msg),
            ChatMode::Whisper { target } => {
                if !self.members.contains_key(&target) {
                    self.send_error(
                        from,
                        ErrorCode::BadTarget,
                        "Die speler is niet in deze plek.".to_owned(),
                    );
                    return;
                }
                self.send_to(from, msg.clone());
                if target != from {
                    self.send_to(target, msg);
                }
            }
        }
    }

    fn set_appearance(&mut self, id: AvatarId, appearance: Appearance) {
        let Some(member) = self.members.get_mut(&id) else {
            return;
        };
        if member.appearance == appearance {
            return;
        }
        member.appearance = appearance;
        self.broadcast(&ServerMsg::AvatarAppearance { id, appearance });
    }

    fn gesture(&mut self, id: AvatarId, kind: GestureKind) {
        let Some(member) = self.members.get_mut(&id) else {
            return;
        };
        match kind {
            // Waving is over at once; it does not replace sitting or dancing.
            GestureKind::Wave => {}
            GestureKind::Dance | GestureKind::Sit => {
                let _ = self.room.stop(id);
                member.gesture = Some(kind);
            }
        }
        self.broadcast(&ServerMsg::AvatarGesture {
            id,
            kind: Some(kind),
        });
    }

    fn tick(&mut self) {
        let steps = self.room.tick();
        if steps.is_empty() {
            return;
        }
        let arrived = steps
            .iter()
            .any(|s| self.room.avatar(s.id).is_some_and(|a| !a.is_walking()));
        let moves = steps
            .iter()
            .map(|step| {
                let dir = direction(step);
                if let Some(member) = self.members.get_mut(&step.id) {
                    member.dir = dir;
                }
                AvatarStep {
                    id: step.id,
                    pos: step.to,
                    z: step.z,
                    dir,
                }
            })
            .collect();
        self.broadcast(&ServerMsg::AvatarMoves { moves });
        if arrived {
            self.update_seated();
        }
    }

    fn avatar_state(&self, id: AvatarId) -> Option<AvatarState> {
        let member = self.members.get(&id)?;
        let avatar = self.room.avatar(id)?;
        Some(AvatarState {
            id,
            user: member.user.id,
            name: member.user.name.clone(),
            pos: avatar.pos(),
            z: avatar.z(),
            dir: member.dir,
            gesture: member.gesture,
            appearance: member.appearance,
        })
    }

    fn send_error(&mut self, id: AvatarId, code: ErrorCode, message: String) {
        self.send_to(id, ServerMsg::Error { code, message });
    }

    fn send_to(&mut self, id: AvatarId, msg: ServerMsg) {
        let delivered = self
            .members
            .get(&id)
            .is_some_and(|m| m.out.try_send(msg).is_ok());
        if !delivered {
            self.drop_members(vec![id]);
        }
    }

    fn broadcast(&mut self, msg: &ServerMsg) {
        self.broadcast_filtered(msg, None);
    }

    fn broadcast_except(&mut self, except: AvatarId, msg: &ServerMsg) {
        self.broadcast_filtered(msg, Some(except));
    }

    fn broadcast_filtered(&mut self, msg: &ServerMsg, except: Option<AvatarId>) {
        let failed: Vec<AvatarId> = self
            .members
            .iter()
            .filter(|(id, _)| Some(**id) != except)
            .filter(|(_, m)| m.out.try_send(msg.clone()).is_err())
            .map(|(&id, _)| id)
            .collect();
        self.drop_members(failed);
    }

    /// Removes members whose outbox is closed (the session ended) or full
    /// (the client cannot keep up). Dropping the outbox tells a still
    /// running session that it is out of the Plek.
    fn drop_members(&mut self, ids: Vec<AvatarId>) {
        for id in ids {
            if self.members.contains_key(&id) {
                tracing::debug!(room_id = %self.info.id, avatar = %id, "verbinding kan niet bijhouden");
                self.leave(id);
            }
        }
    }
}

/// The direction an avatar faces after a step, in screen terms: `x` grows
/// to the bottom right, `y` to the bottom left.
pub fn direction<K>(step: &Step<K>) -> Direction {
    let dx = (step.to.x - step.from.x).signum();
    let dy = (step.to.y - step.from.y).signum();
    match (dx, dy) {
        (1, 1) => Direction::South,
        (1, 0) => Direction::SouthEast,
        (1, -1) => Direction::East,
        (0, -1) => Direction::NorthEast,
        (-1, -1) => Direction::North,
        (-1, 0) => Direction::NorthWest,
        (-1, 1) => Direction::West,
        (0, 1) => Direction::SouthWest,
        _ => Direction::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_world::tile_to_screen;

    #[test]
    fn directions_match_the_screen() {
        // Check every neighbour against where it ends up on screen.
        let from = TilePos::new(5, 5);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if (dx, dy) == (0, 0) {
                    continue;
                }
                let to = TilePos::new(5 + dx, 5 + dy);
                let step = Step {
                    id: 0,
                    from,
                    to,
                    z: 0,
                };
                let a = tile_to_screen(from, 0);
                let b = tile_to_screen(to, 0);
                let sign = |v: f32| (v > 0.0) as i32 - (v < 0.0) as i32;
                let expected = match (sign(b.x - a.x), sign(b.y - a.y)) {
                    (0, 1) => Direction::South,
                    (1, 1) => Direction::SouthEast,
                    (1, 0) => Direction::East,
                    (1, -1) => Direction::NorthEast,
                    (0, -1) => Direction::North,
                    (-1, -1) => Direction::NorthWest,
                    (-1, 0) => Direction::West,
                    (-1, 1) => Direction::SouthWest,
                    other => panic!("unexpected {other:?}"),
                };
                assert_eq!(direction(&step), expected, "step {dx},{dy}");
            }
        }
    }
}
