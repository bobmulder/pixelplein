//! Drawings on whiteboards in the database: one per item, kept with the
//! item wherever it goes (see `pixelplein_protocol::tekening`).

use pixelplein_protocol::UserId;
use pixelplein_protocol::tekening::Drawing;

use crate::db::{Db, DbError, unix_now, user_db_id, user_id};

/// A drawing as stored: the pixels and who drew on it last, if that
/// account is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDrawing {
    pub item: u64,
    pub drawing: Drawing,
    pub by: Option<(UserId, String)>,
}

type Row = (i64, String, Option<i64>, Option<String>);

fn stored((item, pixels, by, name): Row) -> Option<StoredDrawing> {
    Some(StoredDrawing {
        item: u64::try_from(item).ok()?,
        drawing: Drawing::decode(&pixels)?,
        by: by.zip(name).map(|(id, name)| (user_id(id), name)),
    })
}

impl Db {
    /// The drawings on the spul standing in Plek `room`.
    pub async fn drawings_in_room(&self, room: u64) -> Result<Vec<StoredDrawing>, DbError> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT d.item_id, d.pixels, d.drawn_by, u.name \
             FROM drawings d JOIN items i ON i.id = d.item_id \
             LEFT JOIN users u ON u.id = d.drawn_by \
             WHERE i.room_id = ?",
        )
        .bind(i64::try_from(room).unwrap_or(-1))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().filter_map(stored).collect())
    }

    /// The drawing on item `item`, if it has one.
    pub async fn drawing(&self, item: u64) -> Result<Option<StoredDrawing>, DbError> {
        let row: Option<Row> = sqlx::query_as(
            "SELECT d.item_id, d.pixels, d.drawn_by, u.name \
             FROM drawings d LEFT JOIN users u ON u.id = d.drawn_by \
             WHERE d.item_id = ?",
        )
        .bind(i64::try_from(item).unwrap_or(-1))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.and_then(stored))
    }

    /// Keeps the drawing on `item`; an empty one is removed.
    pub async fn save_drawing(
        &self,
        item: u64,
        drawing: &Drawing,
        by: Option<UserId>,
    ) -> Result<(), DbError> {
        let item = i64::try_from(item).unwrap_or(-1);
        if drawing.is_empty() {
            sqlx::query("DELETE FROM drawings WHERE item_id = ?")
                .bind(item)
                .execute(&self.pool)
                .await?;
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO drawings (item_id, pixels, drawn_by, updated_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT(item_id) DO UPDATE SET pixels = excluded.pixels, \
             drawn_by = excluded.drawn_by, updated_at = excluded.updated_at",
        )
        .bind(item)
        .bind(drawing.encode())
        .bind(by.map(user_db_id))
        .bind(unix_now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::TilePos;

    #[tokio::test]
    async fn a_drawing_is_kept_with_its_item_and_goes_when_wiped() {
        let db = Db::memory().await.expect("database");
        let session = db
            .register("Mira", "mira@example.nl", "geheim-wachtwoord")
            .await
            .expect("account");
        let mira = session.account.id;
        let room = db
            .create_room(mira, "Atelier", "kamertje", 10)
            .await
            .expect("plek");
        let item = db
            .insert_item(room.id, Some(mira), "whiteboard", TilePos::new(1, 1), 0, 0)
            .await
            .expect("spul");
        assert_eq!(db.drawing(item).await.expect("query"), None);

        let mut drawing = Drawing::default();
        drawing.apply(&[(5, 2), (6, 3)]);
        db.save_drawing(item, &drawing, Some(mira))
            .await
            .expect("bewaard");
        let stored = db.drawing(item).await.expect("query").expect("er");
        assert_eq!(stored.drawing, drawing);
        assert_eq!(stored.by, Some((mira, "Mira".to_owned())));
        let all = db.drawings_in_room(room.id.0).await.expect("query");
        assert_eq!(all.len(), 1);

        db.save_drawing(item, &Drawing::default(), Some(mira))
            .await
            .expect("bewaard");
        assert_eq!(db.drawing(item).await.expect("query"), None);
    }
}
