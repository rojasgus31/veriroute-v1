use rusqlite::{Connection, Result};

pub struct RouteSelection {
    pub provider_id: String,
    pub endpoint_url: String,
    pub model_slug: String,
    pub cost_per_million_micros: i64,
}

pub fn select_best_route(conn: &Connection, model_slug: &str, require_free: bool) -> Result<Option<RouteSelection>> {
    let query = if require_free {
        r#"
        SELECT p.id, p.endpoint_url, m.model_slug, m.cost_per_million_micros
        FROM providers p
        JOIN provider_models m ON p.id = m.provider_id
        WHERE m.model_slug = ?1
          AND p.canary_breached = 0
          AND m.cost_per_million_micros = 0
        ORDER BY p.trust_score DESC
        LIMIT 1
        "#
    } else {
        r#"
        SELECT p.id, p.endpoint_url, m.model_slug, m.cost_per_million_micros
        FROM providers p
        JOIN provider_models m ON p.id = m.provider_id
        WHERE m.model_slug = ?1
          AND p.canary_breached = 0
        ORDER BY p.trust_score DESC, m.cost_per_million_micros ASC
        LIMIT 1
        "#
    };

    let mut row_stmt = conn.prepare(query)?;
    let mut rows = row_stmt.query([model_slug])?;

    if let Some(row) = rows.next()? {
        Ok(Some(RouteSelection {
            provider_id: row.get(0)?,
            endpoint_url: row.get(1)?,
            model_slug: row.get(2)?,
            cost_per_million_micros: row.get(3)?,
        }))
    } else {
        Ok(None)
    }
}
