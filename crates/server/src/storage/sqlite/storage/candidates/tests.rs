use super::*;

/// The plan of `sql`, one line per step.
fn plan_of(sql: &str) -> Vec<String> {
    let store = SqliteStore::open_in_memory().unwrap();
    let sql = format!("EXPLAIN QUERY PLAN {sql}");
    let mut statement = store.connection.prepare(&sql).unwrap();
    // The plan never depends on the values: none is given.
    let steps = statement.raw_query().mapped(|row| row.get::<_, String>(3));
    steps.map(Result::unwrap).collect()
}

/// Is the first reading of the messages the one of the old messages of a
/// channel, in the index by date?
fn starts_by_date(plan: &[String]) -> bool {
    let first = plan.iter().find(|step| step.contains(" m "));
    first.is_some_and(|step| {
        step.starts_with("SEARCH m USING")
            && step.contains("INDEX messages_by_channel_date (channel_id=? AND ")
            && step.contains('<')
    })
}

fn sorts(plan: &[String]) -> bool {
    plan.iter().any(|step| step.contains("TEMP B-TREE"))
}

/// T117 (c): the retentions read the messages through
/// `messages_by_channel_date`, never the whole table.
#[test]
fn the_retentions_read_the_index_by_channel_and_date() {
    for reach in [CONVERSATIONS_BEFORE, RETENTION] {
        let plan = plan_of(&candidates_sql(reach));
        assert!(starts_by_date(&plan), "{plan:?}");
        let scans = |step: &String| step.starts_with("SCAN m");
        assert!(!plan.iter().any(scans), "{plan:?}");
    }
}

/// The pages of a channel follow the index: sorting what is left at each of
/// them would make the first pass on a long channel endless.
#[test]
fn the_retention_of_a_channel_sorts_nothing() {
    for sql in [chosen_sql(RETENTION), LAST_LOOKED_AT.to_owned()] {
        let plan = plan_of(&sql);
        assert!(starts_by_date(&plan) && !sorts(&plan), "{plan:?}");
    }
}

/// Files expired, messages kept: the messages without files are passed over
/// by bounded pages, up to the last file.
#[test]
fn a_long_channel_without_files_is_read_by_bounded_pages() {
    let store = SqliteStore::open_in_memory().unwrap();
    let scan = u64::from(RETENTION_SCAN);
    let count = 2 * scan + 10;
    let sql = format!(
        "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (1, x'{key}', 'alice', 'alice', 0, 0);
         INSERT INTO channels (id, name, kind, position) VALUES (1, 'x', 'text', 0);
         INSERT INTO messages (channel_id, author_id, body, created_at)
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {count})
             SELECT 1, 1, 'x', i / 3 FROM n;
         INSERT INTO blobs (hash, size) VALUES ('{key}', 5);
         INSERT INTO attachments (message_id, rank, name, size, blob)
             SELECT value, 0, 'x', 5, '{key}' FROM json_each('[2, {count}]');",
        key = "01".repeat(32),
    );
    store.connection.execute_batch(&sql).unwrap();
    let reach = Reach::Retention {
        channel: ChannelId::new(1).unwrap(),
        before: Timestamp(i64::MAX),
        messages_before: None,
    };
    let mut page = Page {
        after: None,
        size: Some(100),
    };
    let mut pages = Vec::new();
    loop {
        let reading = CleanupReader::candidates(&store, reach, page).unwrap();
        let ids = reading.messages.iter().map(|message| message.id.get());
        pages.push(ids.collect::<Vec<_>>());
        let Some(next) = reading.next else { break };
        assert_eq!(next.id.get(), pages.len() as u64 * scan);
        page.after = Some(next);
    }
    assert_eq!(pages, [vec![2], vec![], vec![count]]);
}
