use super::*;
use std::cell::Cell;
use std::future::ready;

#[test]
fn streams_bound_work_and_report_only_committed_counts() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    rt.block_on(async {
        for stream in [PurgeStream::Pending, PurgeStream::Readings] {
            let limit = stream.limit();
            let counts = drain(stream, || ready(Ok::<_, ()>(limit)), || 0.0).await;
            assert_eq!(counts.outcome, Outcome::Saturated);
            assert_eq!((counts.passes, counts.removed), (8, 8 * limit));

            let mut results = [Ok(limit), Err(())].into_iter();
            let counts = drain(stream, || ready(results.next().unwrap()), || 0.0).await;
            assert_eq!(counts.outcome, Outcome::Failed);
            assert_eq!((counts.passes, counts.removed), (2, limit));

            let clock = Cell::new(0.0);
            let counts = drain(
                stream,
                || {
                    clock.set(10_000.0);
                    ready(Ok::<_, ()>(limit))
                },
                || clock.get(),
            )
            .await;
            assert_eq!(counts.outcome, Outcome::Saturated);
            assert_eq!((counts.passes, counts.removed), (1, limit));

            let counts = drain(stream, || ready(Ok::<_, ()>(1)), || 0.0).await;
            assert_eq!(counts.outcome, Outcome::Drained);
            assert_eq!((counts.passes, counts.removed), (1, 1));
        }
        assert_eq!(
            Summary::unavailable().fields(PurgeStream::Readings),
            json!({"operation":"cleanup_readings","outcome":"failed","passes":0,"removed":0})
        );
    });
}
