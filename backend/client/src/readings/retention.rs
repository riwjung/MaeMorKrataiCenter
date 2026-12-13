use super::store::PurgeStream;
use serde::Serialize;
use serde_json::{json, Value};
use std::future::Future;

const PASSES: u8 = 8;
const TIME_BUDGET_MS: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Drained,
    Saturated,
    Failed,
}

pub(crate) struct Summary {
    pub outcome: Outcome,
    pub passes: u8,
    pub removed: u32,
}

impl Summary {
    pub(crate) fn fields(&self, stream: PurgeStream) -> Value {
        let operation = match stream {
            PurgeStream::Pending => "cleanup_pending",
            PurgeStream::Readings => "cleanup_readings",
        };
        json!({"operation": operation, "outcome": self.outcome, "passes": self.passes, "removed": self.removed})
    }

    pub(crate) fn unavailable() -> Self {
        Self {
            outcome: Outcome::Failed,
            passes: 0,
            removed: 0,
        }
    }
}

pub(crate) async fn drain<F, E>(
    stream: PurgeStream,
    mut purge: impl FnMut() -> F,
    now_ms: impl Fn() -> f64,
) -> Summary
where
    F: Future<Output = Result<u32, E>>,
{
    let start = now_ms();
    let mut summary = Summary {
        outcome: Outcome::Saturated,
        passes: 0,
        removed: 0,
    };
    while summary.passes < PASSES {
        summary.passes += 1;
        match purge().await {
            Ok(count) => {
                summary.removed += count;
                if count < stream.limit() {
                    summary.outcome = Outcome::Drained;
                    break;
                }
            }
            Err(_) => {
                summary.outcome = Outcome::Failed;
                break;
            }
        }
        if now_ms() - start >= TIME_BUDGET_MS {
            break;
        }
    }
    summary
}

#[cfg(test)]
mod tests;
