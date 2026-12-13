use backend_client::readings::store::{
    IntakeId, ReadingEntropy, ReadingId, SessionBearer, StoreError,
};

struct Fixed(u8);

impl ReadingEntropy for Fixed {
    fn fill(&self, dest: &mut [u8]) -> Result<(), StoreError> {
        dest.fill(self.0);
        Ok(())
    }
}

#[test]
fn proof_is_bound_to_intake_and_redacted() {
    let id = IntakeId::generate(&Fixed(1)).unwrap();
    let other = IntakeId::generate(&Fixed(2)).unwrap();
    let bearer = SessionBearer::generate(&Fixed(3)).unwrap();
    assert_eq!(format!("{bearer:?}"), "SessionBearer([redacted])");
    let secret = bearer.into_response_secret();
    let proof = SessionBearer::parse(&secret).unwrap().proof();
    let verifier = proof.verifier(&id);
    assert_eq!(format!("{proof:?}"), "SessionProof([redacted])");
    assert!(proof.matches(&id, &verifier));
    assert!(!proof.matches(&other, &verifier));
    assert!(!SessionBearer::generate(&Fixed(4))
        .unwrap()
        .proof()
        .matches(&id, &verifier));
    assert!(SessionBearer::parse(&(secret + "=")).is_none());
    assert!("someone-else".parse::<ReadingId>().is_err());
}
