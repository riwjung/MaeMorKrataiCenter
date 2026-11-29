//! Parses the `row_json` strings of the read batches in `crate::sql` into typed rows. Each
//! Worker maps `RowsError` to its own error type.

use crate::rows::{
    CardArtRow, CardRow, CategoryRow, DailyCardRow, DailyMetaRow, DailyRows, LoveStatusRow,
    PositionRow, ReadingCardRows, ReadingConfigRows, SituationRow, SuggestionRow,
};
use serde::de::DeserializeOwned;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowsError {
    /// A `row_json` string does not match its row type.
    Decode(String),
    /// `daily_meta` has no row: the seed has not run.
    MissingDailyMeta,
    /// The batch returned a different number of result sets than it has statements.
    SetCount { expected: usize, got: usize },
}

impl fmt::Display for RowsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(detail) => write!(f, "master-data row decode error: {detail}"),
            Self::MissingDailyMeta => f.write_str("daily_meta row missing; run the seed"),
            Self::SetCount { expected, got } => {
                write!(f, "expected {expected} D1 result sets, got {got}")
            }
        }
    }
}

pub fn parse_rows<T: DeserializeOwned>(rows: &[String]) -> Result<Vec<T>, RowsError> {
    rows.iter()
        .map(|row| serde_json::from_str(row).map_err(|e| RowsError::Decode(e.to_string())))
        .collect()
}

fn exact_sets<const N: usize>(sets: Vec<Vec<String>>) -> Result<[Vec<String>; N], RowsError> {
    let got = sets.len();
    sets.try_into()
        .map_err(|_| RowsError::SetCount { expected: N, got })
}

pub fn reading_cards_from_sets(sets: Vec<Vec<String>>) -> Result<ReadingCardRows, RowsError> {
    let [love_statuses, cards] = exact_sets::<2>(sets)?;
    Ok(ReadingCardRows {
        love_statuses: parse_rows::<LoveStatusRow>(&love_statuses)?,
        cards: parse_rows::<CardRow>(&cards)?,
    })
}

pub fn daily_from_sets(sets: Vec<Vec<String>>) -> Result<DailyRows, RowsError> {
    let [meta, love_statuses, cards] = exact_sets::<3>(sets)?;
    let meta = parse_rows::<DailyMetaRow>(&meta)?
        .into_iter()
        .next()
        .ok_or(RowsError::MissingDailyMeta)?;
    Ok(DailyRows {
        meta,
        love_statuses: parse_rows::<LoveStatusRow>(&love_statuses)?,
        cards: parse_rows::<DailyCardRow>(&cards)?,
    })
}

pub fn card_art_from_sets(sets: Vec<Vec<String>>) -> Result<Vec<CardArtRow>, RowsError> {
    let [art] = exact_sets::<1>(sets)?;
    parse_rows::<CardArtRow>(&art)
}

pub fn reading_config_from_sets(sets: Vec<Vec<String>>) -> Result<ReadingConfigRows, RowsError> {
    let [categories, situations, suggestions, positions, love_statuses] = exact_sets::<5>(sets)?;
    Ok(ReadingConfigRows {
        categories: parse_rows::<CategoryRow>(&categories)?,
        situations: parse_rows::<SituationRow>(&situations)?,
        suggestions: parse_rows::<SuggestionRow>(&suggestions)?,
        positions: parse_rows::<PositionRow>(&positions)?,
        love_statuses: parse_rows::<LoveStatusRow>(&love_statuses)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS_ROW: &str = r#"{"key":"single","daily_label":"a","reading_label":"b","daily_sort_order":0,"reading_sort_order":0}"#;

    #[test]
    fn parse_rows_decodes_and_rejects() {
        let rows = parse_rows::<LoveStatusRow>(&[STATUS_ROW.to_string()]).unwrap();
        assert_eq!(rows[0].key, "single");
        let err = parse_rows::<LoveStatusRow>(&[r#"{"key":1}"#.to_string()]).unwrap_err();
        assert!(matches!(err, RowsError::Decode(_)), "{err:?}");
    }

    #[test]
    fn missing_daily_meta_is_its_own_error() {
        let err = daily_from_sets(vec![vec![], vec![STATUS_ROW.to_string()], vec![]]).unwrap_err();
        assert_eq!(err, RowsError::MissingDailyMeta);
    }

    #[test]
    fn wrong_set_count_names_both_numbers() {
        let err = reading_cards_from_sets(vec![vec![]]).unwrap_err();
        assert_eq!(
            err,
            RowsError::SetCount {
                expected: 2,
                got: 1
            }
        );
        assert_eq!(
            card_art_from_sets(vec![]).unwrap_err(),
            RowsError::SetCount {
                expected: 1,
                got: 0
            }
        );
    }

    #[test]
    fn display_texts_match_the_client_messages() {
        assert_eq!(
            RowsError::MissingDailyMeta.to_string(),
            "daily_meta row missing; run the seed"
        );
        assert_eq!(
            RowsError::SetCount {
                expected: 5,
                got: 4
            }
            .to_string(),
            "expected 5 D1 result sets, got 4"
        );
        assert!(RowsError::Decode("x".to_string())
            .to_string()
            .starts_with("master-data row decode error: "));
    }
}
