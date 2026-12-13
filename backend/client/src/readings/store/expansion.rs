use super::{
    policy::parse_digest,
    saved::{encode_stage, saved, trace_json, valid_expansion, AuthorizedRow, BY_READING},
    sql::one,
    AuthorizedReading, ExpansionCommit, ExpansionWrite, IntakeId, ReadingId, SessionProof,
    SqlReadingStore, SqlStatement, StageText, StoreError,
};

use serde::Deserialize;

const ACCESS: &str = "
    SELECT json_object('intake', intake_id, 'verifier', verifier) AS row_json
    FROM reading_sessions WHERE reading_id = ?1
        AND expires_at > COALESCE(CAST(?2 AS INTEGER), unixepoch())";

#[derive(Deserialize)]
struct ProofRow {
    intake: String,
    verifier: String,
}

const EXPAND: &str = "
    UPDATE reading_sessions SET expansion_json = ?5
    WHERE reading_id = ?1 AND verifier = ?2
        AND expires_at > COALESCE(CAST(?3 AS INTEGER), unixepoch())
        AND baseline_json = ?4
        AND expansion_json IS NULL";

const EXPANSION_TRACE: &str = "
    INSERT INTO reading_traces (reading_id, stage, trace_json)
    SELECT ?1, 2, ?2 WHERE changes() = 1";

const APPLIED: &str = "SELECT CAST(changes() AS TEXT) AS row_json";

impl SqlReadingStore {
    pub(super) async fn reading_verifier(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<String>, StoreError> {
        let Some(row) = one(self
            .query::<ProofRow>(SqlStatement::new(ACCESS, [id.as_str().into(), self.now()]))
            .await?)?
        else {
            return Ok(None);
        };
        let intake = row
            .intake
            .parse::<IntakeId>()
            .map_err(|_| StoreError::Corrupt)?;
        Ok(proof
            .matches(&intake, &parse_digest(&row.verifier)?)
            .then_some(row.verifier))
    }

    fn saved_by_reading(&self, id: &ReadingId, verifier: &str) -> SqlStatement {
        SqlStatement::new(
            BY_READING,
            [id.as_str().into(), self.now(), verifier.into()],
        )
    }

    async fn authenticate_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedRow>, StoreError> {
        let Some(verifier) = self.reading_verifier(id, proof).await? else {
            return Ok(None);
        };
        let mut sets = self.run(vec![self.saved_by_reading(id, &verifier)]).await?;
        saved(sets.pop().ok_or(StoreError::Corrupt)?, proof)
    }

    pub async fn load_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError> {
        Ok(self
            .authenticate_reading(id, proof)
            .await?
            .map(|row| row.reading))
    }

    pub async fn commit_expansion(
        &self,
        input: ExpansionWrite,
    ) -> Result<ExpansionCommit, StoreError> {
        let Some(row) = self.authenticate_reading(&input.id, &input.proof).await? else {
            return Ok(ExpansionCommit::Inaccessible);
        };
        let reading = row.reading;
        if reading.expansion.is_some() {
            return Ok(ExpansionCommit::Existing(Box::new(reading)));
        }
        if reading.baseline != input.expected_baseline
            || !matches!(reading.baseline.result, StageText::Ready(_))
        {
            return Ok(ExpansionCommit::BaselineIneligible);
        }
        if !valid_expansion(&input.expansion, &reading.baseline) {
            return Err(StoreError::InvalidInput);
        }
        let mut cards = reading.baseline.cards.to_vec();
        cards.push(input.expansion.card.clone());
        let trace = trace_json(&input.trace, &cards, &reading.selection)?;
        let id = input.id.as_str();
        let (manifest, parts) = encode_stage(&input.expansion, &input.id, 2)?;
        let mut statements = vec![SqlStatement::new(
            EXPAND,
            [
                id.into(),
                row.verifier.as_str().into(),
                self.now(),
                row.baseline_manifest.into(),
                manifest.into(),
            ],
        )];
        statements.extend(parts);
        let tail = statements.len();
        statements.extend([
            SqlStatement::new(EXPANSION_TRACE, [id.into(), trace.into()]),
            SqlStatement::new(APPLIED, []),
            self.saved_by_reading(&input.id, &row.verifier),
        ]);
        let mut sets = self.run(statements).await?;
        let [_, applied, winner]: [Vec<String>; 3] = sets
            .split_off(tail)
            .try_into()
            .map_err(|_| StoreError::Corrupt)?;
        let written = match applied.as_slice() {
            [value] if value == "1" => true,
            [value] if value == "0" => false,
            _ => return Err(StoreError::Corrupt),
        };
        let Some(winner) = saved(winner, &input.proof)? else {
            return Ok(ExpansionCommit::Inaccessible);
        };
        match (written, winner.reading.expansion.is_some()) {
            (true, true) => Ok(ExpansionCommit::Created(Box::new(winner.reading))),
            (false, true) => Ok(ExpansionCommit::Existing(Box::new(winner.reading))),
            (false, false) => Ok(ExpansionCommit::BaselineIneligible),
            (true, false) => Err(StoreError::Corrupt),
        }
    }
}
