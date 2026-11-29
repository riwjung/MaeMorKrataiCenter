//! Sort helpers shared by the public (client) and admin assembly code. Ties on the sort
//! order are broken by key or id (SPEC-002 section 4.3).

use crate::rows::LoveStatusRow;
use std::cmp::Ordering;

pub fn by_order_then_key(a_order: i64, a_key: &str, b_order: i64, b_key: &str) -> Ordering {
    a_order.cmp(&b_order).then_with(|| a_key.cmp(b_key))
}

pub fn in_reading_order(mut statuses: Vec<LoveStatusRow>) -> Vec<LoveStatusRow> {
    statuses.sort_by(|a, b| {
        by_order_then_key(a.reading_sort_order, &a.key, b.reading_sort_order, &b.key)
    });
    statuses
}

pub fn in_daily_order(mut statuses: Vec<LoveStatusRow>) -> Vec<LoveStatusRow> {
    statuses
        .sort_by(|a, b| by_order_then_key(a.daily_sort_order, &a.key, b.daily_sort_order, &b.key));
    statuses
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(key: &str, daily: i64, reading: i64) -> LoveStatusRow {
        LoveStatusRow {
            key: key.to_string(),
            daily_label: key.to_string(),
            reading_label: key.to_string(),
            daily_sort_order: daily,
            reading_sort_order: reading,
        }
    }

    #[test]
    fn orders_by_sort_order_then_key() {
        assert_eq!(by_order_then_key(1, "a", 2, "a"), Ordering::Less);
        assert_eq!(by_order_then_key(2, "a", 1, "z"), Ordering::Greater);
        assert_eq!(by_order_then_key(1, "b", 1, "a"), Ordering::Greater);
        assert_eq!(by_order_then_key(1, "a", 1, "a"), Ordering::Equal);
    }

    #[test]
    fn reading_and_daily_orders_differ() {
        let rows = vec![
            status("complicated", 2, 1),
            status("single", 0, 0),
            status("crush", 1, 2),
        ];
        let reading: Vec<String> = in_reading_order(rows.clone())
            .into_iter()
            .map(|s| s.key)
            .collect();
        let daily: Vec<String> = in_daily_order(rows).into_iter().map(|s| s.key).collect();
        assert_eq!(reading, ["single", "complicated", "crush"]);
        assert_eq!(daily, ["single", "crush", "complicated"]);
    }
}
