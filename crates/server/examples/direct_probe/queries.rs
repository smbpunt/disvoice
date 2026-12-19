//! The requests measured, written as the server will run them.

/// Layout read (`storage/sqlite/layout.rs`), with the only filter 0017 adds.
pub(crate) const LAYOUT: &str = "SELECT c.id, c.category_id, c.name, c.kind, c.bitrate_kbps,
        c.position, c.history, c.audience, c.share, c.formatting, c.files, c.keep_files,
        c.keep_messages
     FROM channels c LEFT JOIN categories k ON k.id = c.category_id
     WHERE c.place = 'layout'
     ORDER BY k.position IS NOT NULL, k.position, k.id, c.position, c.id";

/// Categories read with the layout, unchanged.
pub(crate) const CATEGORIES: &str =
    "SELECT id, name, position FROM categories ORDER BY position, id";

/// First page of the conversation list of `?1` (F323): 50 unhidden
/// conversations by last activity, with their last message and unread
/// count. The next pages add `AND (c.last_activity, c.channel_id) < (?2, ?3)`.
pub(crate) const LIST_PAGE: &str = "WITH page AS (
        SELECT c.channel_id, c.kind, c.name, c.last_activity,
               cm.floor_message_id AS floor,
               MAX(cm.floor_message_id, COALESCE(r.last_read_message_id, 0)) AS seen
        FROM conversation_members cm
        JOIN conversations c ON c.channel_id = cm.channel_id
        LEFT JOIN read_states r ON r.user_id = cm.user_id AND r.channel_id = cm.channel_id
        WHERE cm.user_id = ?1 AND cm.hidden = 0
        ORDER BY c.last_activity DESC, c.channel_id DESC LIMIT 50)
     SELECT p.channel_id, p.kind, p.name, p.last_activity, l.id, l.author_id, u.nickname,
            substr(l.body, 1, 120),
            (SELECT COUNT(*) FROM messages m
             WHERE m.channel_id = p.channel_id AND m.id > p.seen AND m.author_id <> ?1)
     FROM page p
     LEFT JOIN messages l ON l.id = (SELECT MAX(id) FROM messages
                                     WHERE channel_id = p.channel_id AND id > p.floor)
     LEFT JOIN users u ON u.id = l.author_id
     ORDER BY p.last_activity DESC, p.channel_id DESC";

/// Participants of one conversation of the page, in order of arrival.
pub(crate) const PARTICIPANTS: &str = "SELECT cm.user_id, u.nickname, u.avatar_id
     FROM conversation_members cm JOIN users u ON u.id = cm.user_id
     WHERE cm.channel_id = ?1 ORDER BY cm.joined_at, cm.user_id";

/// Unread counts of `?1` at connection (F324): the `?2` most recent
/// conversations that have unread messages (`MAX_UNREAD_CONVERSATIONS`).
pub(crate) const DIRECT_UNREAD: &str = "WITH mine AS (
        SELECT cm.channel_id, c.last_activity,
               MAX(cm.floor_message_id, COALESCE(r.last_read_message_id, 0)) AS seen
        FROM conversation_members cm
        JOIN conversations c ON c.channel_id = cm.channel_id
        LEFT JOIN read_states r ON r.user_id = cm.user_id AND r.channel_id = cm.channel_id
        WHERE cm.user_id = ?1),
     unread AS (
        SELECT channel_id, seen FROM mine
        WHERE EXISTS (SELECT 1 FROM messages m WHERE m.channel_id = mine.channel_id
                      AND m.id > mine.seen AND m.author_id <> ?1)
        ORDER BY last_activity DESC, channel_id DESC LIMIT ?2)
     SELECT u.channel_id, COUNT(*) FROM unread u
     JOIN messages m ON m.channel_id = u.channel_id AND m.id > u.seen
     WHERE m.author_id <> ?1
     GROUP BY u.channel_id";

/// Unread counts of the channels as the server computes them today
/// (`ReadStateStore::unread_counts`): every message after the floor.
pub(crate) const CHANNEL_UNREAD_TODAY: &str = "SELECT m.channel_id, COUNT(*),
        SUM(NOT m.mentions_everyone AND EXISTS (SELECT 1 FROM message_mentions mm
            WHERE mm.message_id = m.id AND mm.user_id = ?1)),
        SUM(m.mentions_everyone),
        SUM(NOT m.mentions_everyone AND NOT EXISTS (SELECT 1 FROM message_mentions mm
            WHERE mm.message_id = m.id AND mm.user_id = ?1)
            AND EXISTS (SELECT 1 FROM messages q
            WHERE q.id = m.reply_to AND q.channel_id = m.channel_id
            AND q.author_id = ?1))
     FROM messages m
     LEFT JOIN read_states r ON r.user_id = ?1 AND r.channel_id = m.channel_id
     WHERE m.author_id != ?1 AND m.id > ?2
       AND m.id > COALESCE(r.last_read_message_id, 0)
     GROUP BY m.channel_id ORDER BY m.channel_id";

/// The same counts, driven by the layout channels: a range of
/// `messages_by_channel` per channel instead of every message.
pub(crate) const CHANNEL_UNREAD_BY_LAYOUT: &str = "SELECT m.channel_id, COUNT(*),
        SUM(NOT m.mentions_everyone AND EXISTS (SELECT 1 FROM message_mentions mm
            WHERE mm.message_id = m.id AND mm.user_id = ?1)),
        SUM(m.mentions_everyone),
        SUM(NOT m.mentions_everyone AND NOT EXISTS (SELECT 1 FROM message_mentions mm
            WHERE mm.message_id = m.id AND mm.user_id = ?1)
            AND EXISTS (SELECT 1 FROM messages q
            WHERE q.id = m.reply_to AND q.channel_id = m.channel_id
            AND q.author_id = ?1))
     FROM channels c
     LEFT JOIN read_states r ON r.user_id = ?1 AND r.channel_id = c.id
     JOIN messages m ON m.channel_id = c.id
                    AND m.id > MAX(?2, COALESCE(r.last_read_message_id, 0))
     WHERE c.place = 'layout' AND m.author_id != ?1
     GROUP BY m.channel_id ORDER BY m.channel_id";

/// History page read by the other session during the retention pass
/// (`MESSAGE_COLUMNS` of `storage/sqlite/chat.rs`, copied).
pub(crate) const HISTORY: &str = "SELECT m.id, m.channel_id, m.author_id, u.nickname,
     m.body, m.created_at, m.edited_at, m.mentions_everyone,
     (SELECT group_concat(mm.user_id) FROM message_mentions mm WHERE mm.message_id = m.id),
     m.reply_to, q.author_id, qu.nickname, q.body,
     EXISTS (SELECT 1 FROM pins p WHERE p.message_id = m.id),
     (SELECT json_group_array(json_object('id', a.id, 'name', a.name, 'size', a.size,
         'kind', CASE WHEN a.format IS NULL THEN json_object('type', 'file')
         ELSE json_object('type', 'image', 'format', a.format, 'width', a.width,
                          'height', a.height) END) ORDER BY a.rank)
         FROM attachments a WHERE a.message_id = m.id),
     (SELECT a.name FROM attachments a WHERE a.message_id = q.id ORDER BY a.rank LIMIT 1),
     (SELECT json_group_array(json_object('start', s.start, 'length', s.length,
         'user_id', s.user_id, 'nickname', su.nickname) ORDER BY s.rank)
         FROM mention_spans s JOIN users su ON su.id = s.user_id WHERE s.message_id = m.id),
     (SELECT json_group_array(json_object('start', s.start, 'length', s.length,
         'user_id', s.user_id, 'nickname', su.nickname) ORDER BY s.rank)
         FROM mention_spans s JOIN users su ON su.id = s.user_id WHERE s.message_id = q.id),
     u.avatar_id
     FROM messages m JOIN users u ON u.id = m.author_id
     LEFT JOIN messages q ON q.id = m.reply_to AND q.channel_id = m.channel_id
     LEFT JOIN users qu ON qu.id = q.author_id
     WHERE m.channel_id = ?1 AND m.id > 0 ORDER BY m.id DESC LIMIT 50";

/// One page of retention candidates (`candidates_sql` of
/// `storage/sqlite/storage.rs`) with the natural conversation reach: the
/// planner sorts every old direct message at each page.
pub(crate) const RETENTION_CANDIDATES: &str = "WITH chosen AS (
        SELECT m.id FROM messages m JOIN channels ch ON ch.id = m.channel_id
        WHERE ch.place <> 'layout' AND m.created_at < :before AND m.id > :after
        ORDER BY m.id LIMIT :size)
     SELECT m.id, p.message_id IS NOT NULL, a.id
     FROM chosen c
     JOIN messages m ON m.id = c.id
     LEFT JOIN pins p ON p.message_id = m.id
     LEFT JOIN attachments a ON a.message_id = m.id
     ORDER BY m.id, a.rank";

/// Bounds of a conversation retention pass, read once before it: first
/// and last old direct message (`messages_by_channel_date`, covering).
pub(crate) const RETENTION_BOUNDS: &str = "SELECT MIN(m.id), MAX(m.id)
     FROM channels ch
     JOIN messages m ON m.channel_id = ch.id AND m.created_at < :before
     WHERE ch.place <> 'layout'";

/// One page of retention candidates, the conversation reach read in id
/// order between the bounds: about two rows read per candidate.
pub(crate) const RETENTION_CANDIDATES_BY_ID: &str = "WITH chosen AS (
        SELECT m.id FROM messages m NOT INDEXED
        WHERE m.id > :after AND m.id <= :last AND m.created_at < :before
          AND (SELECT ch.place FROM channels ch WHERE ch.id = m.channel_id) <> 'layout'
        ORDER BY m.id LIMIT :size)
     SELECT m.id, p.message_id IS NOT NULL, a.id
     FROM chosen c
     JOIN messages m ON m.id = c.id
     LEFT JOIN pins p ON p.message_id = m.id
     LEFT JOIN attachments a ON a.message_id = m.id
     ORDER BY m.id, a.rank";
