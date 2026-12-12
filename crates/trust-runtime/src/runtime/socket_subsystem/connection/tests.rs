//! A block's query to the name servers across its attempts (specification 49 §4 item 1).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::{Answer, Lookup};

/// A query that counts itself in `asked` and answers `address`: once `answer` fires, or at once
/// without one.
fn query(
    asked: &Arc<AtomicUsize>,
    answer: Option<oneshot::Receiver<()>>,
    address: &str,
) -> impl FnOnce() -> JoinHandle<Answer> {
    let asked = Arc::clone(asked);
    let address: SocketAddr = address.parse().expect("an address");
    move || {
        asked.fetch_add(1, Ordering::SeqCst);
        tokio::spawn(async move {
            if let Some(answer) = answer {
                let _ = answer.await;
            }
            Ok(vec![address])
        })
    }
}

/// `milliseconds` from now.
fn within(milliseconds: u64) -> Option<Instant> {
    Some(Instant::now() + Duration::from_millis(milliseconds))
}

/// What an attempt took: the addresses of its answer, or none when its time ran out.
fn took(answer: Option<Answer>) -> Option<Vec<SocketAddr>> {
    answer.map(|answer| answer.expect("an answer"))
}

/// Specification 49 §4 item 1, worked by hand: attempts 1 and 2, of 20 ms each, end without an
/// answer while the first query goes unanswered, and ask 1 query between them; attempt 3, during
/// which that query's answer 192.0.2.7 comes, takes it, still 1 query; attempt 4 asks a 2nd and
/// takes its 192.0.2.9. Attempt 5's query is answered only after the attempt failed, so attempt 6
/// does not use that answer, 192.0.2.10, and asks a 4th, which answers 192.0.2.11.
///
/// Catches an attempt that asks again while the block's query is unanswered, so that name servers
/// that do not answer gather a query and a thread for each attempt; an attempt that ignores the
/// answer to the query it waits for; and a late answer taken by a later attempt.
#[test]
fn a_block_asks_the_name_servers_one_query_at_a_time() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let asked = Arc::new(AtomicUsize::new(0));
        let mut lookup = Lookup::default();

        let (answer, unanswered) = oneshot::channel();
        let first = query(&asked, Some(unanswered), "192.0.2.7:2000");
        assert_eq!(
            took(lookup.answer(within(20), first).await),
            None,
            "attempt 1"
        );
        let again = query(&asked, None, "192.0.2.8:2000");
        assert_eq!(
            took(lookup.answer(within(20), again).await),
            None,
            "attempt 2"
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1, "queries after attempt 2");

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let _ = answer.send(());
        });
        let again = query(&asked, None, "192.0.2.8:2000");
        let first_answer = vec!["192.0.2.7:2000".parse().expect("an address")];
        assert_eq!(
            took(lookup.answer(within(2_000), again).await),
            Some(first_answer)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1, "queries after attempt 3");

        let next = query(&asked, None, "192.0.2.9:2000");
        let next_answer = vec!["192.0.2.9:2000".parse().expect("an address")];
        assert_eq!(
            took(lookup.answer(within(2_000), next).await),
            Some(next_answer)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 2, "queries after attempt 4");

        let (answer, unanswered) = oneshot::channel();
        let late = query(&asked, Some(unanswered), "192.0.2.10:2000");
        assert_eq!(
            took(lookup.answer(within(20), late).await),
            None,
            "attempt 5"
        );
        answer.send(()).expect("the query waits");
        tokio::time::sleep(Duration::from_millis(20)).await;
        let fresh = query(&asked, None, "192.0.2.11:2000");
        let fresh_answer = vec!["192.0.2.11:2000".parse().expect("an address")];
        assert_eq!(
            took(lookup.answer(within(2_000), fresh).await),
            Some(fresh_answer)
        );
        assert_eq!(asked.load(Ordering::SeqCst), 4, "queries after attempt 6");
    });
}
