use super::*;

/// The plan of the query of the old messages of the conversations, one
/// line per step.
fn plan_of(store: &SqliteStore) -> Vec<String> {
    let sql = format!(
        "EXPLAIN QUERY PLAN {}",
        candidates_sql(CONVERSATIONS_BEFORE)
    );
    let mut statement = store.connection.prepare(&sql).unwrap();
    let params = named_params! { ":before": 0, ":after": 0, ":size": 100 };
    let rows = statement
        .query_map(params, |row| row.get::<_, String>(3))
        .unwrap();
    rows.map(Result::unwrap).collect()
}

/// T117 (c): the retention of the conversations reads the messages through
/// `messages_by_channel_date`, never the whole table.
#[test]
fn the_conversations_are_read_through_the_index_by_channel_and_date() {
    let store = SqliteStore::open_in_memory().unwrap();
    let plan = plan_of(&store);
    let indexed = |step: &String| {
        step.starts_with("SEARCH m USING") && step.contains("INDEX messages_by_channel_date")
    };
    assert!(plan.iter().any(indexed), "{plan:?}");
    assert!(
        plan.iter().all(|step| !step.starts_with("SCAN m")),
        "{plan:?}"
    );
}
