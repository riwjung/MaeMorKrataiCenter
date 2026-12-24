pub const ADMIT_IP: &str = "
WITH clock(t) AS (SELECT CAST(unixepoch('subsec') * 1000 AS INTEGER))
INSERT INTO reading_ip_admission(ip_key, admitted_at_ms)
SELECT ?1, t FROM clock
WHERE (SELECT COUNT(*) FROM reading_ip_admission
       WHERE ip_key = ?1 AND admitted_at_ms > t - 600000) < 15
";

pub const PURGE_IP: &str = "
DELETE FROM reading_ip_admission
WHERE rowid IN (
    SELECT rowid FROM reading_ip_admission
    WHERE admitted_at_ms <= CAST(unixepoch('subsec') * 1000 AS INTEGER) - 600000
    ORDER BY admitted_at_ms LIMIT 128
)
";

// D41: the previous UTC day's pending holds count only during the first
// five minutes. The admission decision must not depend on a cleanup job.
pub const RESERVE_CLEF: &str = "
WITH clock(day, seconds) AS (SELECT unixepoch('now') / 86400, unixepoch('now') % 86400)
INSERT INTO reading_clef_reservation(reservation_id, utc_day, neurons, settled)
SELECT ?1, day, CAST(?2 AS INTEGER), 0 FROM clock
WHERE CAST(?2 AS INTEGER) BETWEEN 1 AND 8000
  AND (
    SELECT COALESCE(SUM(neurons), 0) FROM reading_clef_reservation
    WHERE utc_day >= day OR (settled = 0 AND utc_day = day - 1 AND seconds < 300)
  ) <= 8000 - CAST(?2 AS INTEGER)
RETURNING utc_day
";

pub const SETTLE_CLEF: &str = "
UPDATE reading_clef_reservation
SET utc_day = CAST(?2 AS INTEGER), neurons = CAST(?3 AS INTEGER), settled = 1
WHERE reservation_id = ?1 AND settled = 0
  AND CAST(?2 AS INTEGER) BETWEEN utc_day AND unixepoch('now') / 86400
  AND CAST(?3 AS INTEGER) BETWEEN 0 AND neurons
";

pub const PURGE_OLD_CLEF: &str = "
DELETE FROM reading_clef_reservation
WHERE rowid IN (
    SELECT rowid FROM reading_clef_reservation
    WHERE utc_day < unixepoch('now') / 86400 - 1
    ORDER BY utc_day LIMIT 128
)
";
