//! The worker's job queue: document requests first, then visible tiles and print bands, then
//! prefetched tiles, each in arrival order. The router pushes and cancels; the worker pops.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use laminapdf_desktop_protocol::{
    DocId, EditCall, Password, PrintBandRequest, Priority, Query, ReqId, SaveCall, TileRequest,
};
use laminapdf_render::CancelToken;

/// One request for the worker.
pub(crate) enum Job {
    Open {
        req: ReqId,
        doc: DocId,
        len: u64,
    },
    Unlock {
        req: ReqId,
        doc: DocId,
        password: Password,
    },
    PageInfo {
        req: ReqId,
        doc: DocId,
    },
    Properties {
        req: ReqId,
        doc: DocId,
    },
    Query {
        req: ReqId,
        doc: DocId,
        query: Query,
    },
    AddSource {
        req: ReqId,
        doc: DocId,
        source: DocId,
        password: Option<Password>,
    },
    AddBlob {
        req: ReqId,
        doc: DocId,
        bytes: Vec<u8>,
    },
    Render(TileRequest),
    Edit {
        req: ReqId,
        doc: DocId,
        call: EditCall,
    },
    Save {
        req: ReqId,
        doc: DocId,
        call: SaveCall,
    },
    Print(PrintBandRequest),
    Close {
        doc: DocId,
    },
}

impl Job {
    /// The request the job answers; `Close` answers none.
    pub(crate) const fn req(&self) -> Option<ReqId> {
        match self {
            Self::Open { req, .. }
            | Self::Unlock { req, .. }
            | Self::PageInfo { req, .. }
            | Self::Properties { req, .. }
            | Self::Query { req, .. }
            | Self::AddSource { req, .. }
            | Self::AddBlob { req, .. }
            | Self::Edit { req, .. }
            | Self::Save { req, .. } => Some(*req),
            Self::Render(tile) => Some(tile.req),
            Self::Print(band) => Some(band.req),
            Self::Close { .. } => None,
        }
    }

    /// Higher goes first: a document request blocks everything the user waits for after it.
    const fn class(&self) -> u8 {
        match self {
            Self::Render(TileRequest {
                priority: Priority::Prefetch,
                ..
            }) => 0,
            // A print band waits for the user like a tile on screen does. The Properties dialog's
            // read may scan the whole file, so the tiles already waiting for the screen go first.
            Self::Render(_) | Self::Print(_) | Self::Properties { .. } => 1,
            _ => 2,
        }
    }
}

/// A job and its place in line.
struct Queued {
    class: u8,
    seq: u64,
    job: Job,
}

impl PartialEq for Queued {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Queued {}

impl PartialOrd for Queued {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Queued {
    /// The heap pops the greatest: the higher class, then the earlier arrival.
    fn cmp(&self, other: &Self) -> Ordering {
        self.class.cmp(&other.class).then_with(|| other.seq.cmp(&self.seq))
    }
}

#[derive(Default)]
struct State {
    jobs: BinaryHeap<Queued>,
    seq: u64,
    closed: bool,
    /// The job the worker is running: its request (`Close` has none), the token that cancels
    /// it, and when it started.
    running: Option<(Option<ReqId>, CancelToken, Instant)>,
}

/// What [`Queue::cancel`] did.
pub(crate) enum Cancelled {
    /// The job was waiting and is gone: the caller answers it.
    Dequeued,
    /// The worker is running it; it answers once the engine call returns.
    Running,
    /// Nothing waits under that id (already answered).
    Unknown,
}

#[derive(Default)]
pub(crate) struct Queue {
    state: Mutex<State>,
    ready: Condvar,
}

impl Queue {
    pub(crate) fn push(&self, job: Job) {
        let mut state = self.lock();
        state.seq += 1;
        let seq = state.seq;
        state.jobs.push(Queued {
            class: job.class(),
            seq,
            job,
        });
        drop(state);
        self.ready.notify_one();
    }

    /// The next job, waiting for one; `None` once the queue is closed.
    pub(crate) fn pop(&self) -> Option<Job> {
        let mut state = self.lock();
        loop {
            if state.closed {
                return None;
            }
            if let Some(queued) = state.jobs.pop() {
                return Some(queued.job);
            }
            state = self.ready.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Marks a job as running: [`Queue::cancel`] reaches it through `token`, and
    /// [`Queue::running_since`] reports when it started.
    pub(crate) fn start(&self, req: Option<ReqId>, token: CancelToken) {
        self.lock().running = Some((req, token, Instant::now()));
    }

    /// When the running job started; `None` while the worker waits for one.
    pub(crate) fn running_since(&self) -> Option<Instant> {
        self.lock().running.as_ref().map(|(_, _, started)| *started)
    }

    /// Clears the running request.
    pub(crate) fn finish(&self) {
        self.lock().running = None;
    }

    pub(crate) fn cancel(&self, req: ReqId) -> Cancelled {
        let mut state = self.lock();
        let before = state.jobs.len();
        state.jobs.retain(|queued| queued.job.req() != Some(req));
        if state.jobs.len() < before {
            return Cancelled::Dequeued;
        }
        match &state.running {
            Some((Some(running), token, _)) if *running == req => {
                token.cancel();
                Cancelled::Running
            }
            _ => Cancelled::Unknown,
        }
    }

    /// Stops the worker: [`Queue::pop`] answers `None` from now on.
    pub(crate) fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        if let Some((_, token, _)) = &state.running {
            token.cancel();
        }
        drop(state);
        self.ready.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use laminapdf_desktop_protocol::{TileAppearance, TileFormat, ViewRotation};

    use super::*;

    fn tile(req: u64, priority: Priority) -> Job {
        Job::Render(TileRequest {
            req: ReqId(req),
            doc: DocId(1),
            page: 0,
            scale: 1.0,
            rotation: ViewRotation::None,
            appearance: TileAppearance::Original,
            x: 0,
            y: 0,
            w: 8,
            h: 8,
            format: TileFormat::Rgba8,
            priority,
        })
    }

    fn print_band(req: u64) -> Job {
        Job::Print(PrintBandRequest {
            req: ReqId(req),
            doc: DocId(1),
            page: 0,
            dpi: 300,
            band: 0,
            format: TileFormat::Bgra8,
        })
    }

    #[test]
    fn cancelling_a_queued_print_band_should_remove_it() {
        let queue = Queue::default();
        queue.push(print_band(1));
        queue.push(print_band(2));
        assert!(matches!(queue.cancel(ReqId(1)), Cancelled::Dequeued));
        assert_eq!(order(&queue, 1), vec![Some(ReqId(2))]);
    }

    #[test]
    fn cancelling_a_running_print_band_should_cancel_its_token() {
        let queue = Queue::default();
        let token = CancelToken::new();
        queue.start(Some(ReqId(7)), token.clone());
        assert!(matches!(queue.cancel(ReqId(7)), Cancelled::Running) && token.is_cancelled());
    }

    #[test]
    fn a_print_band_should_go_before_prefetched_tiles() {
        let queue = Queue::default();
        queue.push(tile(1, Priority::Prefetch));
        queue.push(print_band(2));
        assert_eq!(order(&queue, 1), vec![Some(ReqId(2))]);
    }

    fn order(queue: &Queue, n: usize) -> Vec<Option<ReqId>> {
        (0..n).map(|_| queue.pop().and_then(|job| job.req())).collect()
    }

    #[test]
    fn jobs_should_pop_documents_then_visible_then_prefetched_tiles() {
        let queue = Queue::default();
        queue.push(tile(1, Priority::Prefetch));
        queue.push(tile(2, Priority::Visible));
        queue.push(Job::PageInfo {
            req: ReqId(3),
            doc: DocId(1),
        });
        queue.push(tile(4, Priority::Visible));
        assert_eq!(
            order(&queue, 4),
            [Some(ReqId(3)), Some(ReqId(2)), Some(ReqId(4)), Some(ReqId(1))]
        );
    }

    #[test]
    fn cancelling_a_queued_job_should_remove_it() {
        let queue = Queue::default();
        queue.push(tile(1, Priority::Visible));
        queue.push(tile(2, Priority::Visible));
        assert!(matches!(queue.cancel(ReqId(1)), Cancelled::Dequeued));
        assert_eq!(order(&queue, 1), [Some(ReqId(2))]);
    }

    #[test]
    fn cancelling_the_running_job_should_cancel_its_token() {
        let queue = Queue::default();
        let token = CancelToken::new();
        queue.start(Some(ReqId(5)), token.clone());
        assert!(matches!(queue.cancel(ReqId(5)), Cancelled::Running) && token.is_cancelled());
    }

    #[test]
    fn a_running_job_should_report_when_it_started() {
        let queue = Queue::default();
        let idle = queue.running_since();
        queue.start(None, CancelToken::new());
        assert!(idle.is_none() && queue.running_since().is_some());
    }

    #[test]
    fn a_closed_queue_should_pop_nothing() {
        let queue = Queue::default();
        queue.push(tile(1, Priority::Visible));
        queue.close();
        assert!(queue.pop().is_none());
    }
}
