//! Headless Pixelplein test client.
//!
//! [`Bot`] is one player on a WebSocket connection, used by the server's
//! integration tests. [`load`] runs many bots at once as a load test; the
//! `pixelplein-bot` binary is its command line.

pub mod load;

use std::fmt;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use pixelplein_protocol::{
    AvatarId, AvatarState, ClientMsg, DecodeError, ErrorCode, ItemState, PROTOCOL_VERSION, RoomId,
    RoomInfo, ServerMsg, UserInfo, decode, encode,
};
use pixelplein_world::{LayoutError, RoomLayout};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

/// How long the helpers wait for an expected message by default.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

/// Protocol version this bot speaks.
pub fn protocol_version() -> u32 {
    PROTOCOL_VERSION
}

/// What went wrong for a bot.
#[derive(Debug)]
pub enum BotError {
    /// The WebSocket failed.
    Ws(tokio_tungstenite::tungstenite::Error),
    /// The server closed the connection.
    Closed,
    /// No fitting message arrived in time.
    Timeout,
    /// The server sent something that is not a valid message.
    Decode(DecodeError),
    /// The server refused a request.
    Server { code: ErrorCode, message: String },
    /// The server sent a message the bot did not expect.
    Unexpected(Box<ServerMsg>),
    /// The Plek's floor plan does not parse.
    Layout(LayoutError),
    /// An HTTP request failed.
    Http(String),
}

impl fmt::Display for BotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ws(err) => write!(f, "websocket: {err}"),
            Self::Closed => write!(f, "server closed the connection"),
            Self::Timeout => write!(f, "timed out waiting for the server"),
            Self::Decode(err) => write!(f, "{err}"),
            Self::Server { code, message } => write!(f, "server error {code:?}: {message}"),
            Self::Unexpected(msg) => write!(f, "unexpected message: {msg:?}"),
            Self::Layout(err) => write!(f, "floor plan: {err}"),
            Self::Http(err) => write!(f, "http: {err}"),
        }
    }
}

impl std::error::Error for BotError {}

impl From<tokio_tungstenite::tungstenite::Error> for BotError {
    fn from(err: tokio_tungstenite::tungstenite::Error) -> Self {
        Self::Ws(err)
    }
}

/// The Plek a bot is in, as its snapshot described it.
#[derive(Debug, Clone)]
pub struct JoinedRoom {
    pub id: RoomId,
    pub layout: RoomLayout,
    /// Everyone in the Plek on arrival, the bot included.
    pub avatars: Vec<AvatarState>,
    /// The spul in the Plek on arrival.
    pub items: Vec<ItemState>,
    /// Whether the bot may place spul here.
    pub may_build: bool,
    /// The Plek as the bot sees it.
    pub info: RoomInfo,
}

/// One player on one WebSocket connection.
pub struct Bot {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    user: Option<UserInfo>,
    avatar: Option<AvatarId>,
}

impl Bot {
    /// Opens a connection to `url` (for example `ws://127.0.0.1:8080/ws`).
    pub async fn connect(url: &str) -> Result<Self, BotError> {
        let (ws, _) = connect_async(url).await?;
        Ok(Self {
            ws,
            user: None,
            avatar: None,
        })
    }

    /// Connects and logs in as the guest `name`.
    pub async fn login(url: &str, name: &str) -> Result<Self, BotError> {
        let mut bot = Self::connect(url).await?;
        bot.hello(name).await?;
        Ok(bot)
    }

    /// The player this bot is logged in as.
    pub fn user(&self) -> Option<&UserInfo> {
        self.user.as_ref()
    }

    /// The bot's own avatar in its current Plek.
    pub fn avatar(&self) -> Option<AvatarId> {
        self.avatar
    }

    /// Connects and logs in with the session token of an account.
    pub async fn login_token(url: &str, token: &str) -> Result<Self, BotError> {
        let mut bot = Self::connect(url).await?;
        bot.hello_with(Some(token.to_owned()), None).await?;
        Ok(bot)
    }

    /// Sends `Hello` as a guest and waits for `Welcome`.
    pub async fn hello(&mut self, name: &str) -> Result<&UserInfo, BotError> {
        self.hello_with(None, Some(name.to_owned())).await
    }

    /// Sends `Hello` with a token or guest name and waits for `Welcome`.
    pub async fn hello_with(
        &mut self,
        token: Option<String>,
        guest_name: Option<String>,
    ) -> Result<&UserInfo, BotError> {
        self.send(&ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            token,
            guest_name,
        })
        .await?;
        let user = self
            .expect(DEFAULT_TIMEOUT, |msg| match msg {
                ServerMsg::Welcome { user, .. } => Some(user.clone()),
                _ => None,
            })
            .await?;
        Ok(self.user.insert(user))
    }

    /// Enters a Plek and waits for its snapshot.
    pub async fn join(&mut self, room_id: RoomId) -> Result<JoinedRoom, BotError> {
        self.join_with(room_id, None).await
    }

    /// Enters a Plek with a password for its door.
    pub async fn join_with(
        &mut self,
        room_id: RoomId,
        password: Option<&str>,
    ) -> Result<JoinedRoom, BotError> {
        self.send(&ClientMsg::JoinRoom {
            room_id,
            password: password.map(str::to_owned),
        })
        .await?;
        self.arrival().await
    }

    /// Waits for the snapshot of the Plek the bot arrives in, also when a
    /// teleport or deurmat took it there.
    pub async fn arrival(&mut self) -> Result<JoinedRoom, BotError> {
        let (room, layout, avatars, items) = self
            .expect(DEFAULT_TIMEOUT, |msg| match msg {
                ServerMsg::RoomSnapshot {
                    room,
                    layout,
                    avatars,
                    items,
                } => Some((room.clone(), layout.clone(), avatars.clone(), items.clone())),
                _ => None,
            })
            .await?;
        let me = self.user.as_ref().map(|u| u.id);
        self.avatar = avatars.iter().find(|a| Some(a.user) == me).map(|a| a.id);
        let layout = RoomLayout::parse(&layout).map_err(BotError::Layout)?;
        Ok(JoinedRoom {
            id: room.id,
            layout,
            avatars,
            items,
            may_build: room.may_build,
            info: room,
        })
    }

    /// Sends one message.
    pub async fn send(&mut self, msg: &ClientMsg) -> Result<(), BotError> {
        self.send_raw(&encode(msg)).await
    }

    /// Sends any text frame, valid or not.
    pub async fn send_raw(&mut self, text: &str) -> Result<(), BotError> {
        self.ws.send(Message::text(text)).await?;
        Ok(())
    }

    /// Waits for the next message, or `None` after `timeout`.
    pub async fn recv_timeout(&mut self, timeout: Duration) -> Result<Option<ServerMsg>, BotError> {
        match tokio::time::timeout(timeout, self.recv()).await {
            Ok(result) => result.map(Some),
            Err(_) => Ok(None),
        }
    }

    /// Waits for the next message.
    pub async fn recv(&mut self) -> Result<ServerMsg, BotError> {
        loop {
            match self.ws.next().await {
                Some(Ok(Message::Text(text))) => {
                    return decode(text.as_str()).map_err(BotError::Decode);
                }
                Some(Ok(Message::Close(_))) | None => return Err(BotError::Closed),
                Some(Ok(_)) => continue,
                Some(Err(err)) => return Err(err.into()),
            }
        }
    }

    /// Reads messages until `pick` accepts one, skipping the others. An
    /// `Error` from the server that `pick` does not accept ends the wait.
    pub async fn expect<T>(
        &mut self,
        timeout: Duration,
        mut pick: impl FnMut(&ServerMsg) -> Option<T>,
    ) -> Result<T, BotError> {
        let wait = async {
            loop {
                let msg = self.recv().await?;
                if let Some(found) = pick(&msg) {
                    return Ok(found);
                }
                if let ServerMsg::Error { code, message } = msg {
                    return Err(BotError::Server { code, message });
                }
            }
        };
        tokio::time::timeout(timeout, wait)
            .await
            .unwrap_or(Err(BotError::Timeout))
    }

    /// Waits for an `Error` with `code`, skipping other messages.
    pub async fn expect_error(&mut self, code: ErrorCode) -> Result<String, BotError> {
        self.expect(DEFAULT_TIMEOUT, |msg| match msg {
            ServerMsg::Error { code: c, message } if *c == code => Some(message.clone()),
            _ => None,
        })
        .await
    }

    /// Closes the connection politely.
    pub async fn close(mut self) {
        let _ = self.ws.close(None).await;
    }
}

/// Posts `body` as JSON to `path` on the HTTP server at `addr` (such as
/// `127.0.0.1:8080`) and returns the status code and the body of the
/// answer. A minimal HTTP/1.1 client for tests of the account endpoints.
pub async fn post_json<T: serde::Serialize>(
    addr: &str,
    path: &str,
    body: &T,
) -> Result<(u16, String), BotError> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let body = serde_json::to_string(body).map_err(|e| BotError::Http(e.to_string()))?;
    let mut stream = TcpStream::connect(addr)
        .await
        .map_err(|e| BotError::Http(e.to_string()))?;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|e| BotError::Http(e.to_string()))?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .await
        .map_err(|e| BotError::Http(e.to_string()))?;
    let status = response
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| BotError::Http(format!("odd answer: {response}")))?;
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_current_protocol() {
        assert_eq!(protocol_version(), PROTOCOL_VERSION);
    }
}
