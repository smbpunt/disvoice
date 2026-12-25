use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::oneshot;

use super::*;

fn password(text: &str) -> ServerPassword {
    ServerPassword::new(text).unwrap()
}

/// Takes every place.
async fn occupy(work: &PasswordWork) -> Vec<OwnedSemaphorePermit> {
    let mut taken = Vec::new();
    for _ in 0..PLACES {
        taken.push(work.place().await.unwrap());
    }
    assert_eq!(work.places.available_permits(), 0);
    taken
}

/// The computations run four by four: each waits for three others (fewer
/// would block for ever), and a fifth is never seen.
#[tokio::test]
async fn at_most_four_computations_at_once() {
    let work = Arc::new(PasswordWork::default());
    let (running, together) = (Arc::new(AtomicUsize::new(0)), Arc::new(Barrier::new(4)));
    let computations: Vec<_> = (0..40)
        .map(|_| {
            let (work, running, together) = (
                Arc::clone(&work),
                Arc::clone(&running),
                Arc::clone(&together),
            );
            tokio::spawn(async move {
                let place = work.place().await.unwrap();
                let job = move || {
                    let seen = running.fetch_add(1, Ordering::SeqCst) + 1;
                    together.wait();
                    std::thread::sleep(Duration::from_millis(1));
                    running.fetch_sub(1, Ordering::SeqCst);
                    seen
                };
                compute(place, job).await.unwrap()
            })
        })
        .collect();
    for computation in computations {
        let seen = computation.await.unwrap();
        assert!(seen <= 4, "{seen} at once");
    }
    assert_eq!(work.places.available_permits(), 4);
}

/// A session dropped in the middle of its computation keeps its place until
/// the computation ends.
#[tokio::test]
async fn an_abandoned_computation_keeps_its_place() {
    let work = PasswordWork::default();
    let place = work.place().await.unwrap();
    let (started, starting) = oneshot::channel();
    let (finish, finished) = std::sync::mpsc::channel::<()>();
    let session = tokio::spawn(compute(place, move || {
        started.send(()).unwrap();
        finished.recv().unwrap();
    }));
    starting.await.unwrap();
    session.abort();
    assert!(session.await.unwrap_err().is_cancelled());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(work.places.available_permits(), 3);
    finish.send(()).unwrap();
    let all = work.places.acquire_many(4);
    let all = tokio::time::timeout(Duration::from_secs(10), all).await;
    assert!(all.is_ok(), "place given back at the end");
}

/// Checks and hashes both wait for a place, then give their result.
#[tokio::test]
async fn checks_and_hashes_wait_for_a_place() {
    let work = PasswordWork::default();
    let digest = work.hash(password("secret")).await.unwrap();
    let taken = occupy(&work).await;
    let given = Some(password("secret"));
    let mut check = Box::pin(work.check(Some(digest), given, std::future::pending()));
    let mut hash = Box::pin(work.hash(password("autre")));
    let brief = Duration::from_millis(50);
    assert!(tokio::time::timeout(brief, &mut check).await.is_err());
    assert!(tokio::time::timeout(brief, &mut hash).await.is_err());
    drop(taken);
    assert_eq!(check.await.unwrap(), Some(PasswordCheck::Granted));
    assert!(hash.await.is_ok());
}

/// A client gone before its turn: nothing is computed, even if a place is
/// freed at the very moment it leaves, and the next one has its turn.
#[tokio::test]
async fn a_client_gone_while_waiting_is_not_computed() {
    let work = PasswordWork::default();
    let digest = work.hash(password("secret")).await.unwrap();
    let taken = occupy(&work).await;
    let given = || Some(password("secret"));
    let (leave, left) = oneshot::channel::<()>();
    let left = async {
        let _ = left.await;
    };
    let mut gone = Box::pin(work.check(Some(digest.clone()), given(), left));
    let next = work.check(Some(digest), given(), std::future::pending());
    let waited = tokio::time::timeout(Duration::from_millis(50), &mut gone).await;
    assert!(waited.is_err(), "still waiting");
    leave.send(()).unwrap();
    drop(taken);
    assert_eq!(gone.await.unwrap(), None);
    assert_eq!(next.await.unwrap(), Some(PasswordCheck::Granted));
}

/// Public server, or no password given: answered without a place.
#[tokio::test]
async fn a_check_without_computation_waits_for_nothing() {
    let work = PasswordWork::default();
    let digest = work.hash(password("secret")).await.unwrap();
    let _taken = occupy(&work).await;
    let stays = std::future::pending;
    let public = work.check(None, Some(password("x")), stays()).await;
    assert_eq!(public.unwrap(), Some(PasswordCheck::Granted));
    let missing = work.check(Some(digest), None, stays()).await;
    assert_eq!(missing.unwrap(), Some(PasswordCheck::Missing));
}
