use rusqlite::Connection;

pub fn record_canary_hit(conn: &Connection, token: &str) -> Result<bool, rusqlite::Error> {
    let provider_id: Option<String> = conn.query_row(
        "SELECT provider_id FROM canary_runs WHERE canary_token = ?1 AND triggered = 0",
        [token],
        |row| row.get(0),
    ).optional()?;

    if let Some(prov_id) = provider_id {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        conn.execute(
            "UPDATE canary_runs SET triggered = 1, triggered_at = ?1 WHERE canary_token = ?2",
            (now, token),
        )?;

        // Breach detected! Drop provider trust score to 0 and mark canary_breached = 1
        conn.execute(
            "UPDATE providers SET trust_score = 0.0, canary_breached = 1 WHERE id = ?1",
            [&prov_id],
        )?;

        Ok(true)
    } else {
        Ok(false)
    }
}
// Helper trait extension for optional queries
trait OptionalExt<T> {
    fn optional(self) -> Result<Option<T>, rusqlite::Error>;
}
impl<T> OptionalExt<T> for Result<T, rusqlite::Error> {
    fn optional(self) -> Result<Option<T>, rusqlite::Error> {
        match self {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }
}
