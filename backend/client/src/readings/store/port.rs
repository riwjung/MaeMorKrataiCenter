use super::*;
use async_trait::async_trait;

#[async_trait]
impl ReadingStore for SqlReadingStore {
    async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError> {
        self.load_active().await
    }

    async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
        self.load_published(id).await
    }

    async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
        self.load_policy().await
    }

    async fn load_catalog(
        &self,
        policy: &PolicyIdentity,
    ) -> Result<Option<Vec<CatalogRevision>>, StoreError> {
        self.load_catalog(policy).await
    }

    async fn issue_screening(&self, input: NewScreening) -> Result<IssuedScreening, StoreError> {
        self.issue_screening(input).await
    }

    async fn load_confirmation(
        &self,
        id: &IntakeId,
        proof: &SessionProof,
    ) -> Result<Confirmation, StoreError> {
        self.load_confirmation(id, proof).await
    }

    async fn refresh_presentation(
        &self,
        id: &IntakeId,
        proof: &SessionProof,
        policy: &PolicyIdentity,
        from_generation: u64,
        active_release: &ActiveRelease,
    ) -> Result<RefreshResult, StoreError> {
        self.refresh_presentation(id, proof, policy, from_generation, active_release)
            .await
    }

    async fn commit_start(&self, input: StartWrite) -> Result<StartCommit, StoreError> {
        self.commit_start(input).await
    }

    async fn load_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError> {
        self.load_reading(id, proof).await
    }

    async fn commit_expansion(&self, input: ExpansionWrite) -> Result<ExpansionCommit, StoreError> {
        self.commit_expansion(input).await
    }

    async fn delete_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<bool, StoreError> {
        self.delete_reading(id, proof).await
    }

    async fn purge_stream(&self, stream: PurgeStream) -> Result<u32, StoreError> {
        self.purge_stream(stream).await
    }
}
