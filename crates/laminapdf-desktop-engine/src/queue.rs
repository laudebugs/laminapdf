//! The worker's job queue: document requests first, then visible tiles and print bands, then Edit
//! mode's reads of a page, then prefetched tiles, each in arrival order. The router pushes and
//! cancels; the worker pops.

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
        /// A person waits on it: an Edit mode read of a page that goes before the tiles.
        urgent: bool,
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

    /// A document request blocks everything the user waits for after it.
    const fn class(&self) -> Class {
        match self {
            Self::Render(TileRequest {
                priority: Priority::Prefetch,
                ..
            }) => Class::Prefetch,
            // After an edit, Edit mode reads the pages again while the person waits for the
            // edited page's pixels: those reads go after the tiles on screen, unless a person
            // waits on one.
            Self::Query {
                query, urgent: false, ..
            } if is_page_read(query) => Class::PageRead,
            // A print band waits for the user like a tile on screen does. The Properties dialog's
            // read may scan the whole file, so the tiles already waiting for the screen go first.
            Self::Render(_) | Self::Print(_) | Self::Properties { .. } => Class::OnScreen,
            _ => Class::Document,
        }
    }
}

/// Where a job goes in line ([`Job::class`]): declared in the order they go, last first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    /// Tiles drawn ahead of the scroll.
    Prefetch,
    /// Edit mode's reads of a page, which wait for the tiles on screen.
    PageRead,
    /// Tiles on screen, print bands and the Properties dialog's read.
    OnScreen,
    /// Every other request about the document.
    Document,
}

/// Whether `query` is one of Edit mode's reads of a page, which wait for the tiles on screen.
const fn is_page_read(query: &Query) -> bool {
    matches!(
        query,
        Query::AddedObjects { .. } | Query::ContentObjects { .. } | Query::TextRuns { .. } | Query::PathDetails { .. }
    )
}

/// A job and its place in line.
struct Queued {
    class: Class,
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

    fn content_objects(req: u64, urgent: bool) -> Job {
        Job::Query {
            req: ReqId(req),
            doc: DocId(1),
            query: Query::ContentObjects { index: 0 },
            urgent,
        }
    }

    #[test]
    fn a_visible_tile_should_go_before_the_page_reads_queued_ahead_of_it() {
        let queue = Queue::default();
        queue.push(content_objects(1, false));
        queue.push(tile(2, Priority::Prefetch));
        queue.push(tile(3, Priority::Visible));
        assert_eq!(order(&queue, 3), [Some(ReqId(3)), Some(ReqId(1)), Some(ReqId(2))]);
    }

    #[test]
    fn an_urgent_page_read_should_go_before_visible_tiles() {
        let queue = Queue::default();
        queue.push(tile(1, Priority::Visible));
        queue.push(content_objects(2, true));
        assert_eq!(order(&queue, 2), [Some(ReqId(2)), Some(ReqId(1))]);
    }

    #[test]
    fn a_read_that_is_not_a_page_read_should_go_before_visible_tiles() {
        let queue = Queue::default();
        queue.push(tile(1, Priority::Visible));
        queue.push(Job::Query {
            req: ReqId(2),
            doc: DocId(1),
            query: Query::Outline,
            urgent: false,
        });
        assert_eq!(order(&queue, 2), [Some(ReqId(2)), Some(ReqId(1))]);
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
