//! End of the queue of a task that answers requests. Dropping its receiver is
//! not enough: a request sent at that very instant may be accepted, then stay
//! in the queue for as long as someone may still send to it. Whoever waits for
//! its answer then waits forever, and the whole application with them.

use std::future::Future;

use tokio::sync::mpsc;

/// Receiving end of a queue of requests.
pub(crate) trait Inbox: Send {
    /// Refuses the requests from now on.
    fn close(&mut self);

    /// Drops the next request; `false` once none is left nor on its way.
    fn drop_next(&mut self) -> impl Future<Output = bool> + Send;
}

impl<T: Send> Inbox for mpsc::Receiver<T> {
    fn close(&mut self) {
        self.close();
    }

    async fn drop_next(&mut self) -> bool {
        self.recv().await.is_some()
    }
}

impl<T: Send> Inbox for mpsc::UnboundedReceiver<T> {
    fn close(&mut self) {
        self.close();
    }

    async fn drop_next(&mut self) -> bool {
        self.recv().await.is_some()
    }
}

/// To be called by a task that ends: nothing more enters its queue, and every
/// request accepted so far is dropped, which tells those who wait for it.
pub(crate) async fn let_go(mut inbox: impl Inbox) {
    inbox.close();
    while inbox.drop_next().await {}
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::oneshot;

    use super::*;

    /// Maximum wait, wide for a loaded machine.
    const WAIT: Duration = Duration::from_secs(30);

    /// The slot taken stands for a request on its way when the queue closes.
    #[tokio::test]
    async fn a_request_on_its_way_when_the_queue_closes_is_dropped() {
        let (requests, inbox) = mpsc::channel(1);
        let on_its_way = requests.reserve().await.unwrap();
        let ending = tokio::spawn(let_go(inbox));
        requests.closed().await;
        let (reply, answer) = oneshot::channel::<()>();
        on_its_way.send(reply);
        let answered = tokio::time::timeout(WAIT, answer).await;
        assert!(answered.expect("dropped").is_err());
        ending.await.unwrap();
    }

    #[tokio::test]
    async fn the_requests_already_there_are_dropped_and_the_next_refused() {
        let (requests, inbox) = mpsc::unbounded_channel();
        let (reply, answer) = oneshot::channel::<()>();
        requests.send(reply).unwrap();
        let_go(inbox).await;
        assert!(answer.await.is_err());
        assert!(requests.send(oneshot::channel().0).is_err());
    }
}
