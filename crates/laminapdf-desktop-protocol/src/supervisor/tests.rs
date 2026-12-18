//! The supervisor against the in-process fake engine (`fake`).

use super::fake::{self, FakeSpawner, Mode};
use super::*;
use crate::{Password, TileFormat};

struct NoFiles;

impl RangeServer for NoFiles {
    fn read(&self, _: DocId, _: u64, _: u32) -> io::Result<Vec<u8>> {
        Err(io::Error::other("no files"))
    }
}

fn fast_config() -> Config {
    Config {
        heartbeat_timeout: Duration::from_millis(300),
        reply_timeout: Duration::from_secs(5),
        start_timeout: Duration::from_secs(5),
        backoff: Duration::from_millis(10),
        ..Config::default()
    }
}

/// A supervisor of fakes in `mode`, its spawner (which counts engines), and its events. An engine
/// that crashes after `Ready` waits until `start` has returned (`FakeSpawner::held`).
fn start(mode: Mode) -> (Supervisor, FakeSpawner, mpsc::Receiver<Event>) {
    let spawner = FakeSpawner::held(mode);
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let supervisor = Supervisor::start(
        Box::new(spawner.clone()),
        Arc::new(NoFiles),
        fast_config(),
        move |_, event| {
            // Crash events are `crashes`'s to check: here, the restarts and failures alone.
            if !matches!(event, Event::Log(_) | Event::Crashed { .. }) {
                let _ = lock(&tx).send(event);
            }
        },
    );
    match supervisor {
        Ok(supervisor) => {
            spawner.release();
            (supervisor, spawner, rx)
        }
        Err(error) => panic!("the fake engine did not start: {error}"),
    }
}

fn next_event(rx: &mpsc::Receiver<Event>) -> Option<Event> {
    rx.recv_timeout(Duration::from_secs(5)).ok()
}

fn open(supervisor: &Supervisor) -> Reply {
    supervisor.request(|req| ToEngine::OpenDocument {
        req,
        doc: DocId(1),
        len: 11,
    })
}

#[test]
fn a_request_should_get_its_own_reply() {
    let (supervisor, _, _) = start(Mode::Healthy);
    assert!(matches!(
        open(&supervisor),
        Ok((FromEngine::Opened { page_count: 3, .. }, _))
    ));
}

#[test]
fn concurrent_requests_should_each_get_their_reply() {
    let (supervisor, _, _) = start(Mode::Healthy);
    let threads: Vec<_> = (1..=8_u32)
        .map(|w| {
            let supervisor = supervisor.clone();
            thread::spawn(move || {
                supervisor.request(|req| {
                    ToEngine::RenderTile(crate::TileRequest {
                        req,
                        doc: DocId(1),
                        page: 0,
                        scale: 1.0,
                        rotation: crate::ViewRotation::None,
                        appearance: crate::TileAppearance::Original,
                        x: 0,
                        y: 0,
                        w,
                        h: 1,
                        format: TileFormat::Rgba8,
                        priority: crate::Priority::Visible,
                    })
                })
            })
        })
        .collect();
    let widths: Vec<_> = threads
        .into_iter()
        .map(|t| match t.join() {
            Ok(Ok((FromEngine::Tile { w, .. }, _))) => w,
            _ => 0,
        })
        .collect();
    assert_eq!(widths, (1..=8).collect::<Vec<_>>());
}

#[test]
fn a_killed_engine_should_be_restarted_with_a_new_pid() {
    let (supervisor, _, events) = start(Mode::Healthy);
    let before = supervisor.pid();
    supervisor.kill();
    let restarted = next_event(&events);
    assert!(matches!(restarted, Some(Event::Restarted { pid }) if Some(pid) != before));
}

#[test]
fn a_request_after_a_restart_should_reach_the_new_engine() {
    let (supervisor, _, events) = start(Mode::Healthy);
    supervisor.kill();
    let _ = next_event(&events);
    // Until the restart handler returns, the gate answers Lost: ask again until it opens.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut reply = open(&supervisor);
    while matches!(reply, Err(SupervisorError::Lost)) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
        reply = open(&supervisor);
    }
    assert!(reply.is_ok());
}

#[test]
fn a_crash_should_fail_the_requests_in_flight() {
    let (supervisor, _, _) = start(Mode::Silent);
    let waiting = {
        let supervisor = supervisor.clone();
        thread::spawn(move || open(&supervisor))
    };
    thread::sleep(Duration::from_millis(50));
    supervisor.kill();
    assert!(matches!(waiting.join(), Ok(Err(SupervisorError::Lost))));
}

#[test]
fn an_engine_that_misses_its_heartbeats_should_be_restarted() {
    let (_supervisor, spawns, events) = start(Mode::Silent);
    assert!(matches!(next_event(&events), Some(Event::Restarted { .. })) && spawns.spawns() == 2);
}

#[test]
fn a_fourth_crash_within_the_window_should_mark_the_engine_failed() {
    let (supervisor, spawns, events) = start(Mode::CrashAfterReady);
    let mut seen = Vec::new();
    while let Some(event) = next_event(&events) {
        let failed = event == Event::Failed;
        seen.push(event);
        if failed {
            break;
        }
    }
    let restarts = seen.iter().filter(|e| matches!(e, Event::Restarted { .. })).count();
    assert_eq!(
        (restarts, seen.last(), spawns.spawns(), supervisor.has_failed()),
        (3, Some(&Event::Failed), 4, true)
    );
}

#[test]
fn a_failed_engine_should_refuse_requests() {
    let (supervisor, _, events) = start(Mode::CrashAfterReady);
    while next_event(&events).is_some_and(|e| e != Event::Failed) {}
    assert!(matches!(open(&supervisor), Err(SupervisorError::Failed)));
}

#[test]
fn a_held_engine_should_crash_only_once_released() {
    // What keeps the crash tests from racing `start`: on a slow machine, `start` may install the
    // engine long after `Ready`. Here nothing crashes until the release, even held past the
    // heartbeat timeout, since a held engine beats while it waits.
    let config = fast_config();
    let held_for = config.heartbeat_timeout * 2;
    let spawner = FakeSpawner::held(Mode::CrashAfterReady);
    let (tx, crashed) = mpsc::channel();
    let tx = Mutex::new(tx);
    let started = Supervisor::start(Box::new(spawner.clone()), Arc::new(NoFiles), config, move |_, event| {
        if matches!(event, Event::Crashed { .. }) {
            let _ = lock(&tx).send(());
        }
    });
    let before = crashed.recv_timeout(held_for).is_ok();
    spawner.release();
    let after = crashed.recv_timeout(Duration::from_secs(5)).is_ok();
    assert_eq!((started.is_ok(), before, after), (true, false, true));
}

#[test]
fn backoff_should_double_with_each_recent_crash() {
    // The first engine's 30 ms of life begin once `start` has returned (`start` releases it), so
    // a clock started before `start` measures at least the backoffs and the four lives.
    let started = Instant::now();
    let (_supervisor, _, events) = start(Mode::CrashAfterReady);
    while next_event(&events).is_some_and(|e| e != Event::Failed) {}
    // 10 + 20 + 40 ms of backoff, plus 30 ms of life for each of the four engines.
    assert!(started.elapsed() >= Duration::from_millis(190));
}

#[test]
fn an_engine_that_dies_as_it_starts_should_never_stay_installed() {
    // It dies right after `Ready`: either the start fails, or the death counts as a crash and
    // every restart dies too, until the engine is marked failed. Never a dead engine in place.
    let spawner = FakeSpawner::new(Mode::DieAtOnce);
    let started = Supervisor::start(Box::new(spawner), Arc::new(NoFiles), fast_config(), |_, _| {});
    let settled = match started {
        Err(_) => true,
        Ok(supervisor) => {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !supervisor.has_failed() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            supervisor.has_failed()
        }
    };
    assert!(settled);
}

#[test]
fn requests_from_other_threads_should_wait_out_the_reopening() {
    let spawner = FakeSpawner::new(Mode::Healthy);
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let supervisor = Supervisor::start(
        Box::new(spawner),
        Arc::new(NoFiles),
        fast_config(),
        move |engine, event| {
            if matches!(event, Event::Restarted { .. }) {
                // The handler's own request goes through; another thread's, made now, does not.
                let own = open(engine).is_ok();
                let other = {
                    let engine = engine.clone();
                    thread::spawn(move || open(&engine)).join()
                };
                let _ = lock(&tx).send((own, matches!(other, Ok(Err(SupervisorError::Lost)))));
            }
        },
    )
    .unwrap();
    supervisor.kill();
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).ok(), Some((true, true)));
}

#[test]
fn a_panicking_restart_handler_should_not_lock_out_requests() {
    let spawner = FakeSpawner::new(Mode::Healthy);
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let supervisor = Supervisor::start(Box::new(spawner), Arc::new(NoFiles), fast_config(), move |_, event| {
        if matches!(event, Event::Restarted { .. }) {
            let _ = lock(&tx).send(());
            panic!("the owner's handler failed");
        }
    })
    .unwrap();
    supervisor.kill();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    // The handler's thread unwinds just after it signalled; give a slow runner time. The
    // deadline must outlast one request's own timeout (`fast_config`'s `reply_timeout`, 5 s):
    // a single slow open on a loaded Windows runner (#601) used up the whole window.
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut reply = open(&supervisor);
    while reply.is_err() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
        reply = open(&supervisor);
    }
    assert!(reply.is_ok());
}

#[test]
fn shutdown_should_not_restart_the_engine() {
    let (supervisor, spawns, events) = start(Mode::Healthy);
    supervisor.shutdown();
    assert!(
        events.recv_timeout(Duration::from_millis(300)).is_err() && spawns.spawns() == 1 && supervisor.pid().is_none()
    );
}

#[test]
fn an_unlock_should_carry_its_password() {
    let (supervisor, _, _) = start(Mode::Healthy);
    let reply = supervisor.request(|req| ToEngine::UnlockDocument {
        req,
        doc: DocId(1),
        password: Password::new("secret".into()),
    });
    assert!(matches!(reply, Ok((FromEngine::Unlocked { .. }, _))));
}

/// A font list whose scan takes longer than an engine may take to start.
#[derive(Debug)]
struct SlowFonts;

impl FontServer for SlowFonts {
    fn faces(&self) -> Vec<FontFace> {
        thread::sleep(Duration::from_millis(600));
        Vec::new()
    }

    fn read(&self, _: u32) -> io::Result<Vec<u8>> {
        Err(io::Error::other("no fonts"))
    }
}

#[test]
fn a_slow_font_scan_should_not_hold_up_the_engines_start() {
    let config = Config {
        start_timeout: Duration::from_millis(300),
        fonts: Some(Arc::new(SlowFonts)),
        ..fast_config()
    };
    let started = Supervisor::start(
        Box::new(FakeSpawner::new(Mode::Healthy)),
        Arc::new(NoFiles),
        config,
        |_, _| {},
    );
    let supervisor = started.unwrap_or_else(|error| panic!("the scan held up the start: {error}"));
    assert!(open(&supervisor).is_ok());
    supervisor.shutdown();
}

/// A crash event's how and panic.
type Crash = (String, Option<Box<crate::crash::PanicSummary>>);

/// The crash events of a supervisor of fakes in `mode`, as they come.
fn crashes(mode: Mode) -> (Supervisor, mpsc::Receiver<Crash>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let spawner = FakeSpawner::held(mode);
    let supervisor = Supervisor::start(
        Box::new(spawner.clone()),
        Arc::new(NoFiles),
        fast_config(),
        move |_, event| {
            if let Event::Crashed { how, panic, .. } = event {
                let _ = lock(&tx).send((how, panic));
            }
        },
    );
    match supervisor {
        Ok(supervisor) => {
            spawner.release();
            (supervisor, rx)
        }
        Err(error) => panic!("the fake engine did not start: {error}"),
    }
}

#[test]
fn a_crash_should_say_how_the_engine_ended() {
    let (_supervisor, crashes) = crashes(Mode::CrashAfterReady);
    let crash = crashes.recv_timeout(Duration::from_secs(5)).ok();
    assert_eq!(crash, Some(("killed".to_owned(), None)));
}

#[test]
fn a_panic_should_reach_the_crash_event_with_its_summary() {
    let (_supervisor, crashes) = crashes(Mode::PanicAfterReady);
    let panic = crashes
        .recv_timeout(Duration::from_secs(5))
        .ok()
        .and_then(|(_, panic)| panic);
    assert_eq!(panic.map(|summary| *summary), Some(fake::fake_panic()));
}

#[test]
fn a_shutdown_should_not_count_as_a_crash() {
    let (supervisor, crashes) = crashes(Mode::Healthy);
    supervisor.shutdown();
    assert!(crashes.recv_timeout(Duration::from_millis(300)).is_err());
}

/// The crash names the engine that crashed, so its minidump can be joined to it, and the
/// restart still follows, with another engine. The engine dies on the open sent after `start`
/// returns: one that died on a timer could die before `start` installed it, and `start` would fail.
#[test]
fn a_crash_should_name_the_crashed_engine_and_still_be_followed_by_a_restart() {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let supervisor = Supervisor::start(
        Box::new(FakeSpawner::new(Mode::DieOnOpen)),
        Arc::new(NoFiles),
        fast_config(),
        move |_, event| match event {
            Event::Crashed { pid, .. } => drop(lock(&tx).send(("crashed", pid))),
            Event::Restarted { pid } => drop(lock(&tx).send(("restarted", pid))),
            _ => {}
        },
    )
    .unwrap_or_else(|error| panic!("the fake engine did not start: {error}"));
    let first = supervisor.pid();
    assert!(matches!(open(&supervisor), Err(SupervisorError::Lost)));
    let events: Vec<(&str, u32)> = rx.iter().take(2).collect();
    supervisor.shutdown();
    let crashed = events.first().map(|&(_, pid)| pid);
    let restarted = events.get(1).map(|&(_, pid)| pid);
    assert_eq!(
        (
            events.iter().map(|&(name, _)| name).collect::<Vec<_>>(),
            crashed == first,
            restarted != first
        ),
        (vec!["crashed", "restarted"], true, true)
    );
}
