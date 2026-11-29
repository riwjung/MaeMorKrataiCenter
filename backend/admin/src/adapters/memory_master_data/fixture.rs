//! A small fixed copy of the 12 master tables for host tests (not the full seed). Every
//! value passes the contract validation, so GET bodies can be PUT back unchanged.

use super::MasterState;
use backend_master_data::rows::{
    CardArtRow, CardRow, CategoryRow, DailyCardRow, DailyMetaRow, LoveStatusRow, PositionRow,
    SituationRow, SuggestionRow, TextMap,
};

pub const THE_FOOL_ART: &str = "/cards/v3/the-fool-e11e1ee168a4.webp";
pub const THE_MAGICIAN_ART: &str = "/cards/v3/the-magician-0123456789ab.webp";

fn texts(pairs: &[(&str, Option<&str>)]) -> TextMap {
    pairs
        .iter()
        .map(|(key, text)| (key.to_string(), text.map(str::to_string)))
        .collect()
}

fn status(key: &str, daily: i64, reading: i64) -> (String, LoveStatusRow) {
    (
        key.to_string(),
        LoveStatusRow {
            key: key.to_string(),
            daily_label: format!("Daily {key}"),
            reading_label: format!("Reading {key}"),
            daily_sort_order: daily,
            reading_sort_order: reading,
        },
    )
}

fn card(
    id: &str,
    art: Option<&str>,
    sort_order: i64,
    meanings: TextMap,
    details: TextMap,
) -> (String, CardRow) {
    (
        id.to_string(),
        CardRow {
            id: id.to_string(),
            name: format!("Card {id}"),
            keyword: format!("Keyword {id}"),
            art: art.map(str::to_string),
            sort_order,
            meanings,
            details,
        },
    )
}

fn situation(key: &str, category: Option<&str>, sort_order: i64) -> (String, SituationRow) {
    (
        key.to_string(),
        SituationRow {
            key: key.to_string(),
            category: category.map(str::to_string),
            label: format!("Situation {key}"),
            sort_order,
        },
    )
}

fn suggestion(id: &str, category: Option<&str>, sort_order: i64) -> (String, SuggestionRow) {
    (
        id.to_string(),
        SuggestionRow {
            id: id.to_string(),
            category: category.map(str::to_string),
            text: format!("Question {id}"),
            sort_order,
        },
    )
}

fn position(key: &str, sort_order: i64) -> (String, PositionRow) {
    (
        key.to_string(),
        PositionRow {
            key: key.to_string(),
            label: format!("Position {key}"),
            sort_order,
        },
    )
}

fn category(key: &str, sort_order: i64) -> (String, CategoryRow) {
    (
        key.to_string(),
        CategoryRow {
            key: key.to_string(),
            label: format!("Category {key}"),
            icon: "*".to_string(),
            hint: format!("Hint {key}"),
            sort_order,
        },
    )
}

/// Love statuses `single` (daily 0, reading 0), `crush` (daily 1, reading 2),
/// `complicated` (daily 2, reading 1). Cards `the-fool` (art, art entry, partial texts),
/// `the-magician` (art, no art entry), `six-of-wands` (no art). Daily entry for
/// `the-fool` only, version `daily-v1-draft-2026-10-20`. Categories `love`, `work`;
/// situations `current_job`, `job_seeking` (work) and `side_project` (uncategorized);
/// suggestions `love-1`, `work-1` and `loose-1` (uncategorized); positions past, present, future.
pub fn state() -> MasterState {
    MasterState {
        love_statuses: [
            status("single", 0, 0),
            status("crush", 1, 2),
            status("complicated", 2, 1),
        ]
        .into_iter()
        .collect(),
        cards: [
            card(
                "the-fool",
                Some(THE_FOOL_ART),
                0,
                texts(&[
                    ("single", Some("Fool single")),
                    ("crush", Some("Fool crush")),
                ]),
                texts(&[
                    ("single", Some("Fool single details")),
                    ("complicated", None),
                ]),
            ),
            card(
                "the-magician",
                Some(THE_MAGICIAN_ART),
                1,
                texts(&[]),
                texts(&[]),
            ),
            card("six-of-wands", None, 2, texts(&[]), texts(&[])),
        ]
        .into_iter()
        .collect(),
        card_art: [(
            "the-fool".to_string(),
            CardArtRow {
                id: "the-fool".to_string(),
                art: THE_FOOL_ART.to_string(),
                width: 637,
                height: 1024,
                rendered_width: 600,
                rendered_height: 965,
                sha256: "0a".repeat(32),
                bytes: 48_213,
                sort_order: 0,
            },
        )]
        .into_iter()
        .collect(),
        daily_meta: Some(DailyMetaRow {
            schema_version: 1,
            version: "daily-v1-draft-2026-10-20".to_string(),
            updated: "2026-10-20".to_string(),
            status: "draft_pending_owner_review".to_string(),
            scope: "Homepage one-card daily guidance.".to_string(),
            auto_fallback_to_general_or_spread: false,
        }),
        daily_cards: [(
            "the-fool".to_string(),
            DailyCardRow {
                card_id: "the-fool".to_string(),
                name: "The Fool".to_string(),
                arcana: "major".to_string(),
                reading_mode: "daily_single".to_string(),
                time_horizon: "today".to_string(),
                orientation: "upright_only".to_string(),
                content_status: "assistant_draft_pending_review".to_string(),
                approved_for_web: false,
                theme: "Theme".to_string(),
                overview: "Overview\nsecond line".to_string(),
                work: "Work".to_string(),
                money: "Money".to_string(),
                rabbit_message: "Rabbit".to_string(),
                colors: "Yellow".to_string(),
                affirmation: "Affirmation".to_string(),
                summary_theme: Some("Summary".to_string()),
                overview_theme: None,
                sort_order: 0,
                love_by_status: texts(&[("single", Some("Daily single")), ("complicated", None)]),
            },
        )]
        .into_iter()
        .collect(),
        categories: [category("love", 0), category("work", 1)]
            .into_iter()
            .collect(),
        situations: [
            situation("current_job", Some("work"), 0),
            situation("job_seeking", Some("work"), 1),
            situation("side_project", None, 2),
        ]
        .into_iter()
        .collect(),
        suggestions: [
            suggestion("love-1", Some("love"), 0),
            suggestion("work-1", Some("work"), 0),
            suggestion("loose-1", None, 1),
        ]
        .into_iter()
        .collect(),
        positions: [
            position("past", 0),
            position("present", 1),
            position("future", 2),
        ]
        .into_iter()
        .collect(),
    }
}
