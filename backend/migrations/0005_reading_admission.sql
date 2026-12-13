CREATE TABLE reading_ip_admission (
    ip_key TEXT NOT NULL CHECK(length(ip_key) = 64),
    admitted_at_ms INTEGER NOT NULL CHECK(admitted_at_ms >= 0)
);

CREATE INDEX reading_ip_admission_lookup ON reading_ip_admission(ip_key, admitted_at_ms);
CREATE INDEX reading_ip_admission_expiry ON reading_ip_admission(admitted_at_ms);

CREATE TABLE reading_clef_reservation (
    reservation_id TEXT PRIMARY KEY NOT NULL CHECK(length(reservation_id) = 36),
    utc_day INTEGER NOT NULL CHECK(utc_day >= 0),
    neurons INTEGER NOT NULL CHECK(neurons BETWEEN 0 AND 8000),
    settled INTEGER NOT NULL CHECK(settled IN (0, 1)),
    CHECK(settled = 1 OR neurons > 0)
);

CREATE INDEX reading_clef_reservation_day ON reading_clef_reservation(utc_day);
CREATE INDEX reading_clef_reservation_pending ON reading_clef_reservation(settled) WHERE settled = 0;
