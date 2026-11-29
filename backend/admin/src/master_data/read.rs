//! Pure assembly of the admin GET bodies from the shared master-data rows. Shared by the D1
//! and memory adapters. Bodies use the write types, so each record can be PUT back.
//! Orders: cards and daily entries by `sort_order` then key; love-status maps carry every
//! current love-status key (`null` where no text is stored) and drop stale keys;
//! `missing_fields` lists the `null` daily texts in daily love-status order.

use crate::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite, CategoryWrite, DailyCardWrite,
    DailyContent, DailyVariants, LoveStatusWrite, LoveTextMap, PositionWrite, SituationWrite,
    SuggestionRecord,
};
use backend_master_data::order::{by_order_then_key, in_daily_order, in_reading_order};
use backend_master_data::rows::{
    CardArtRow, DailyCardRow, DailyRows, ReadingCardRows, ReadingConfigRows, TextMap,
    MISSING_LOVE_TEXT_PREFIX,
};

fn fill(keys: &[String], mut texts: TextMap) -> LoveTextMap {
    keys.iter()
        .map(|key| (key.clone(), texts.remove(key).flatten()))
        .collect()
}

pub fn assemble_admin_cards(rows: ReadingCardRows) -> Vec<CardWrite> {
    let keys: Vec<String> = rows.love_statuses.into_iter().map(|s| s.key).collect();
    let mut cards = rows.cards;
    cards.sort_by(|a, b| by_order_then_key(a.sort_order, &a.id, b.sort_order, &b.id));
    cards
        .into_iter()
        .map(|card| CardWrite {
            meanings: fill(&keys, card.meanings),
            details: fill(&keys, card.details),
            id: card.id,
            name: card.name,
            keyword: card.keyword,
            art: card.art,
            sort_order: card.sort_order,
        })
        .collect()
}

fn daily_entry(keys: &[String], card: DailyCardRow) -> DailyCardWrite {
    let love_by_status = fill(keys, card.love_by_status);
    let missing_fields = keys
        .iter()
        .filter(|key| matches!(love_by_status.get(key.as_str()), Some(None)))
        .map(|key| format!("{MISSING_LOVE_TEXT_PREFIX}{key}"))
        .collect();
    DailyCardWrite {
        card_id: card.card_id,
        name: card.name,
        arcana: card.arcana,
        reading_mode: card.reading_mode,
        time_horizon: card.time_horizon,
        orientation: card.orientation,
        content_status: card.content_status,
        approved_for_web: card.approved_for_web,
        missing_fields: Some(missing_fields),
        variants: DailyVariants {
            summary_theme: card.summary_theme,
            overview_theme: card.overview_theme,
        },
        content: DailyContent {
            theme: card.theme,
            overview: card.overview,
            work: card.work,
            money: card.money,
            love_by_status,
            rabbit_message: card.rabbit_message,
            colors: card.colors,
            affirmation: card.affirmation,
        },
        sort_order: card.sort_order,
    }
}

pub fn assemble_admin_daily(rows: DailyRows) -> AdminDailyDocument {
    let keys: Vec<String> = in_daily_order(rows.love_statuses)
        .into_iter()
        .map(|s| s.key)
        .collect();
    let mut cards = rows.cards;
    cards.sort_by(|a, b| by_order_then_key(a.sort_order, &a.card_id, b.sort_order, &b.card_id));
    let meta = rows.meta;
    AdminDailyDocument {
        schema_version: meta.schema_version,
        version: meta.version,
        updated: meta.updated,
        status: meta.status,
        scope: meta.scope,
        auto_fallback_to_general_or_spread: meta.auto_fallback_to_general_or_spread,
        cards: cards
            .into_iter()
            .map(|card| daily_entry(&keys, card))
            .collect(),
    }
}

pub fn assemble_admin_card_art(rows: Vec<CardArtRow>) -> Vec<CardArtWrite> {
    let mut rows = rows;
    rows.sort_by(|a, b| by_order_then_key(a.sort_order, &a.id, b.sort_order, &b.id));
    rows.into_iter()
        .map(|row| CardArtWrite {
            id: row.id,
            art: row.art,
            width: row.width,
            height: row.height,
            rendered_width: row.rendered_width,
            rendered_height: row.rendered_height,
            sha256: row.sha256,
            bytes: row.bytes,
        })
        .collect()
}

/// Every stored situation (the table holds no love situations; love situations are the
/// love statuses) and every suggestion, including uncategorized ones (D10).
pub fn assemble_admin_reading_config(rows: ReadingConfigRows) -> AdminReadingConfig {
    let mut categories = rows.categories;
    categories.sort_by(|a, b| by_order_then_key(a.sort_order, &a.key, b.sort_order, &b.key));
    let mut situations = rows.situations;
    situations.sort_by(|a, b| by_order_then_key(a.sort_order, &a.key, b.sort_order, &b.key));
    let mut suggestions = rows.suggestions;
    suggestions.sort_by(|a, b| by_order_then_key(a.sort_order, &a.id, b.sort_order, &b.id));
    let mut positions = rows.positions;
    positions.sort_by(|a, b| by_order_then_key(a.sort_order, &a.key, b.sort_order, &b.key));
    AdminReadingConfig {
        categories: categories
            .into_iter()
            .map(|c| CategoryWrite {
                key: c.key,
                label: c.label,
                icon: c.icon,
                hint: c.hint,
                sort_order: c.sort_order,
            })
            .collect(),
        situations: situations
            .into_iter()
            .map(|s| SituationWrite {
                key: s.key,
                category: s.category,
                label: s.label,
                sort_order: s.sort_order,
            })
            .collect(),
        suggestions: suggestions
            .into_iter()
            .map(|s| SuggestionRecord {
                id: s.id,
                category: s.category,
                text: s.text,
                sort_order: s.sort_order,
            })
            .collect(),
        positions: positions
            .into_iter()
            .map(|p| PositionWrite {
                key: p.key,
                label: p.label,
                sort_order: p.sort_order,
            })
            .collect(),
        love_statuses: in_reading_order(rows.love_statuses)
            .into_iter()
            .map(|s| LoveStatusWrite {
                key: s.key,
                daily_label: s.daily_label,
                reading_label: s.reading_label,
                daily_sort_order: s.daily_sort_order,
                reading_sort_order: s.reading_sort_order,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::memory_master_data::fixture;
    use backend_master_data::rows::DailyMetaRow;

    fn card_rows() -> ReadingCardRows {
        let state = fixture::state();
        ReadingCardRows {
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.cards.values().rev().cloned().collect(),
        }
    }

    #[test]
    fn cards_are_ordered_and_carry_every_current_love_key() {
        let mut rows = card_rows();
        rows.cards[0]
            .meanings
            .insert("stale_key".to_string(), Some("x".to_string()));
        let cards = assemble_admin_cards(rows);
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["the-fool", "the-magician", "six-of-wands"]);
        let fool = &cards[0];
        let keys: Vec<&str> = fool.meanings.keys().map(String::as_str).collect();
        assert_eq!(keys, ["complicated", "crush", "single"]);
        assert_eq!(fool.meanings["complicated"], None);
        assert_eq!(fool.meanings["single"].as_deref(), Some("Fool single"));
        assert_eq!(fool.details["complicated"], None);
        assert!(cards.iter().all(|c| !c.meanings.contains_key("stale_key")));
        assert!(cards[2].meanings.values().all(Option::is_none));
    }

    #[test]
    fn daily_missing_fields_follow_daily_order() {
        let state = fixture::state();
        let doc = assemble_admin_daily(DailyRows {
            meta: state.daily_meta.clone().unwrap(),
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.daily_cards.values().cloned().collect(),
        });
        assert_eq!(doc.version, "daily-v1-draft-2026-10-20");
        assert_eq!(
            doc.cards[0].missing_fields.as_deref(),
            Some(
                &[
                    "content.love_by_status.crush".to_string(),
                    "content.love_by_status.complicated".to_string()
                ][..]
            )
        );
        assert_eq!(
            doc.cards[0].content.love_by_status["single"].as_deref(),
            Some("Daily single")
        );
    }

    #[test]
    fn card_art_is_ordered_by_card_sort_order() {
        let mut rows: Vec<CardArtRow> = fixture::state().card_art.into_values().collect();
        let mut second = rows[0].clone();
        second.id = "a-card".to_string();
        second.sort_order = 5;
        rows.insert(0, second);
        let art = assemble_admin_card_art(rows);
        assert_eq!(art[0].id, "the-fool");
        assert_eq!(art[1].id, "a-card");
        assert_eq!(art[0].rendered_height, 965);
    }

    #[test]
    fn reading_config_keeps_uncategorized_items_and_reading_order() {
        let state = fixture::state();
        let config = assemble_admin_reading_config(ReadingConfigRows {
            categories: state.categories.values().cloned().collect(),
            situations: state.situations.values().cloned().collect(),
            suggestions: state.suggestions.values().cloned().collect(),
            positions: state.positions.values().cloned().collect(),
            love_statuses: state.love_statuses.values().cloned().collect(),
        });
        let situations: Vec<(&str, Option<&str>)> = config
            .situations
            .iter()
            .map(|s| (s.key.as_str(), s.category.as_deref()))
            .collect();
        assert_eq!(
            situations,
            [
                ("current_job", Some("work")),
                ("job_seeking", Some("work")),
                ("side_project", None)
            ]
        );
        let suggestions: Vec<&str> = config.suggestions.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(suggestions, ["love-1", "work-1", "loose-1"]);
        let statuses: Vec<&str> = config
            .love_statuses
            .iter()
            .map(|s| s.key.as_str())
            .collect();
        assert_eq!(statuses, ["single", "complicated", "crush"]);
        let positions: Vec<&str> = config.positions.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(positions, ["past", "present", "future"]);
    }

    #[test]
    fn every_get_record_deserializes_as_its_write_type() {
        for card in assemble_admin_cards(card_rows()) {
            let json = serde_json::to_string(&card).unwrap();
            assert_eq!(serde_json::from_str::<CardWrite>(&json).unwrap(), card);
        }
        let state = fixture::state();
        let doc = assemble_admin_daily(DailyRows {
            meta: DailyMetaRow {
                version: "daily-v1".to_string(),
                ..state.daily_meta.clone().unwrap()
            },
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.daily_cards.values().cloned().collect(),
        });
        let json = serde_json::to_string(&doc).unwrap();
        assert_eq!(
            serde_json::from_str::<AdminDailyDocument>(&json).unwrap(),
            doc
        );
        let entry_json = serde_json::to_string(&doc.cards[0]).unwrap();
        assert!(serde_json::from_str::<DailyCardWrite>(&entry_json).is_ok());
    }
}
