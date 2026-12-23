-- SPEC-006: one AI summary attempt per reading, with its own Free-pool cap.
-- The row lives as long as the reading, so a revisit can never charge or call twice.
-- No question text, proof or summary is stored here.
CREATE TABLE reading_summary_reservation (
    reading_id TEXT PRIMARY KEY NOT NULL REFERENCES reading_sessions (reading_id) ON DELETE CASCADE,
    utc_day INTEGER NOT NULL CHECK(utc_day >= 0),
    neurons INTEGER NOT NULL CHECK(neurons BETWEEN 0 AND 1500),
    settled INTEGER NOT NULL CHECK(settled IN (0, 1)),
    CHECK(settled = 1 OR neurons > 0)
);

CREATE INDEX reading_summary_reservation_day ON reading_summary_reservation(utc_day);
