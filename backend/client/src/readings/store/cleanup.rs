use super::{
    sql::{decode, one},
    PurgeStream, ReadingId, SessionProof, SqlReadingStore, SqlStatement, StoreError,
};

const DELETE: &str = "
    DELETE FROM reading_sessions WHERE reading_id = ?1 AND verifier = ?2
        AND expires_at > COALESCE(CAST(?3 AS INTEGER), unixepoch())";
const DELETE_PENDING: &str = "
    DELETE FROM reading_clearances WHERE intake_id IN (
        SELECT intake_id FROM reading_clearances
        WHERE expires_at <= COALESCE(CAST(?1 AS INTEGER), unixepoch())
        ORDER BY expires_at, intake_id LIMIT ?2
    )";
const DELETE_EXPIRED_READINGS: &str = "
    DELETE FROM reading_sessions WHERE reading_id IN (
        SELECT reading_id FROM reading_sessions
        WHERE expires_at <= COALESCE(CAST(?1 AS INTEGER), unixepoch())
        ORDER BY expires_at, reading_id LIMIT ?2
    )";
const ROW_COUNT: &str = "SELECT CAST(changes() AS TEXT) AS row_json";

fn count(rows: Vec<String>, max: u32) -> Result<u32, StoreError> {
    one(decode::<u32>(rows)?)?
        .filter(|value| *value <= max)
        .ok_or(StoreError::Corrupt)
}

impl SqlReadingStore {
    pub async fn delete_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<bool, StoreError> {
        let Some(verifier) = self.reading_verifier(id, proof).await? else {
            return Ok(false);
        };
        let sets = self
            .run(vec![
                SqlStatement::new(DELETE, [id.as_str().into(), verifier.into(), self.now()]),
                SqlStatement::new(ROW_COUNT, []),
            ])
            .await?;
        let [_, affected]: [Vec<String>; 2] = sets.try_into().map_err(|_| StoreError::Corrupt)?;
        Ok(count(affected, 1)? == 1)
    }

    pub async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError> {
        let delete = match stream {
            PurgeStream::Pending => DELETE_PENDING,
            PurgeStream::Readings => DELETE_EXPIRED_READINGS,
        };
        let sets = self
            .run(vec![
                SqlStatement::new(delete, [self.now(), u64::from(stream.limit()).into()]),
                SqlStatement::new(ROW_COUNT, []),
            ])
            .await?;
        let [_, affected]: [Vec<String>; 2] = sets.try_into().map_err(|_| StoreError::Corrupt)?;
        count(affected, stream.limit())
    }
}
