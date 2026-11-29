//! Static read SQL for the master-data tables (battleground B1 of SPEC-002a). Every
//! statement is a `SELECT` returning one TEXT column `row_json` built with `json_object`.
//! Moved from `client/src/adapters/d1_master_data.rs` by SPEC-002b-p1 (D16).

pub const LOVE_STATUSES_SQL: &str = r#"SELECT json_object('key', "key", 'daily_label', daily_label, 'reading_label', reading_label, 'daily_sort_order', daily_sort_order, 'reading_sort_order', reading_sort_order) AS row_json FROM love_statuses"#;

pub const CARDS_SQL: &str = r#"SELECT json_object('id', c.id, 'name', c.name, 'keyword', c.keyword, 'art', c.art, 'sort_order', c.sort_order, 'meanings', json((SELECT json_group_object(m.love_status, m.text) FROM card_meanings m WHERE m.card_id = c.id)), 'details', json((SELECT json_group_object(d.love_status, d.text) FROM card_details d WHERE d.card_id = c.id))) AS row_json FROM cards c"#;

pub const CARD_ART_SQL: &str = r#"SELECT json_object('id', a.card_id, 'art', a.art, 'width', a.width, 'height', a.height, 'rendered_width', a.rendered_width, 'rendered_height', a.rendered_height, 'sha256', a.sha256, 'bytes', a.bytes, 'sort_order', c.sort_order) AS row_json FROM card_art a JOIN cards c ON c.id = a.card_id"#;

pub const DAILY_META_SQL: &str = r#"SELECT json_object('schema_version', schema_version, 'version', version, 'updated', updated, 'status', status, 'scope', scope, 'auto_fallback_to_general_or_spread', auto_fallback_to_general_or_spread) AS row_json FROM daily_meta WHERE id = 1"#;

pub const DAILY_CARDS_SQL: &str = r#"SELECT json_object('card_id', d.card_id, 'name', d.name, 'arcana', d.arcana, 'reading_mode', d.reading_mode, 'time_horizon', d.time_horizon, 'orientation', d.orientation, 'content_status', d.content_status, 'approved_for_web', d.approved_for_web, 'theme', d.theme, 'overview', d.overview, 'work', d.work, 'money', d.money, 'rabbit_message', d.rabbit_message, 'colors', d.colors, 'affirmation', d.affirmation, 'summary_theme', d.summary_theme, 'overview_theme', d.overview_theme, 'sort_order', d.sort_order, 'love_by_status', json((SELECT json_group_object(t.love_status, t.text) FROM daily_love_texts t WHERE t.card_id = d.card_id))) AS row_json FROM daily_cards d"#;

pub const CATEGORIES_SQL: &str = r#"SELECT json_object('key', "key", 'label', label, 'icon', icon, 'hint', hint, 'sort_order', sort_order) AS row_json FROM categories"#;

pub const SITUATIONS_SQL: &str = r#"SELECT json_object('key', "key", 'category', category, 'label', label, 'sort_order', sort_order) AS row_json FROM situations"#;

pub const SUGGESTIONS_SQL: &str = r#"SELECT json_object('id', id, 'category', category, 'text', text, 'sort_order', sort_order) AS row_json FROM suggestions"#;

pub const POSITIONS_SQL: &str = r#"SELECT json_object('key', "key", 'label', label, 'sort_order', sort_order) AS row_json FROM positions"#;

/// One `D1Database::batch` per endpoint. The `*_from_sets` functions read the result sets
/// in this order.
pub const READING_CARDS_BATCH: &[&str] = &[LOVE_STATUSES_SQL, CARDS_SQL];
pub const DAILY_CARDS_BATCH: &[&str] = &[DAILY_META_SQL, LOVE_STATUSES_SQL, DAILY_CARDS_SQL];
pub const CARD_ART_BATCH: &[&str] = &[CARD_ART_SQL];
pub const READING_CONFIG_BATCH: &[&str] = &[
    CATEGORIES_SQL,
    SITUATIONS_SQL,
    SUGGESTIONS_SQL,
    POSITIONS_SQL,
    LOVE_STATUSES_SQL,
];
