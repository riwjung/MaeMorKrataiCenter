use super::{DrawEntropy, LifecycleError};
use backend_engine_a::knowledge::{CardKey, ReleaseSnapshot};

const DECK_SIZE: usize = 78;
const WORD_RANGE: u64 = 1u64 << u32::BITS;
const MAX_WORDS_PER_CARD: usize = 64;

pub(super) struct SystemDrawEntropy;

impl DrawEntropy for SystemDrawEntropy {
    fn word(&self) -> Result<u32, LifecycleError> {
        let mut bytes = [0; 4];
        getrandom::getrandom(&mut bytes).map_err(|_| LifecycleError)?;
        Ok(u32::from_le_bytes(bytes))
    }
}

fn sample_index(remaining: usize, entropy: &dyn DrawEntropy) -> Result<usize, LifecycleError> {
    let bound = u64::try_from(remaining).map_err(|_| LifecycleError)?;
    let limit = WORD_RANGE - WORD_RANGE % bound;
    for _ in 0..MAX_WORDS_PER_CARD {
        let word = u64::from(entropy.word()?);
        if word < limit {
            return usize::try_from(word % bound).map_err(|_| LifecycleError);
        }
    }
    Err(LifecycleError)
}

pub(super) fn draw<const N: usize>(
    release: &ReleaseSnapshot,
    excluded: &[CardKey],
    entropy: &dyn DrawEntropy,
) -> Result<[CardKey; N], LifecycleError> {
    let mut pool: Vec<_> = release.card_keys().cloned().collect();
    if pool.len() != DECK_SIZE {
        return Err(LifecycleError);
    }
    for key in excluded {
        let index = pool
            .iter()
            .position(|card| card == key)
            .ok_or(LifecycleError)?;
        pool.swap_remove(index);
    }
    if N > pool.len() {
        return Err(LifecycleError);
    }
    let mut selected = Vec::with_capacity(N);
    for _ in 0..N {
        let index = sample_index(pool.len(), entropy)?;
        selected.push(pool.swap_remove(index));
    }
    selected.try_into().map_err(|_| LifecycleError)
}
