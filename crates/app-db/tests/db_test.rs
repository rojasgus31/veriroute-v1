use app_db::establish_connection;

#[test]
fn test_db_migration_and_constraints() {
    let conn = establish_connection(":memory:").unwrap();

    // Verify tables exist by inserting test data using rusqlite params! macro
    conn.execute(
        "INSERT INTO providers (id, name, endpoint_url, created_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params!["prov-1", "OpenRouter Free", "https://openrouter.ai/api", 123456],
    ).unwrap();

    let count: i64 = conn.query_row("SELECT COUNT(*) FROM providers", [], |row| row.get(0)).unwrap();
    assert_eq!(count, 1);
}

#[test]
fn test_real_db_schema() {
    let conn = establish_connection(":memory:").unwrap();
    conn.execute(
        "INSERT INTO api_keys (id, key_hash, balance_micros, created_at) VALUES ('key-1', 'hash123', 5000000, 1000)",
        [],
    ).unwrap();

    let balance: i64 = conn.query_row("SELECT balance_micros FROM api_keys WHERE id = 'key-1'", [], |r| r.get(0)).unwrap();
    assert_eq!(balance, 5000000);
}
