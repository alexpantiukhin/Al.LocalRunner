use crate::common::loopback::layout;
use crate::common::TempDir;
use lr_abstractions::fakes::ManualClock;
use lr_abstractions::{Clock, Frame, Listener, Transport};
use lr_cli::commands::slot_cmd::{acquire_with, release_with, Hooked};
use lr_cli::commands::timefmt::format_time;
use lr_cli::paths::Layout;
use lr_core::Timestamp;
use lr_net::{IpcAccess, IpcListener};
use lr_proto::{
    BrokerToHub, HubToBroker, SlotAcquire, SlotDenied, SlotGranted, SlotRelease, SlotReleased,
    Welcome, HEARTBEAT_INTERVAL_S, PROTOCOL_VERSION,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

const START: Timestamp = Timestamp(1_795_459_151_000);
const YIELDS: usize = 1_000_000;
const HANG: Duration = Duration::from_secs(120);

async fn bounded<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(HANG, f)
        .await
        .expect("the hook and the fake broker finish")
}

fn at(secs: u64) -> Timestamp {
    START.plus_secs(secs)
}

fn log_of(dir: &TempDir) -> PathBuf {
    dir.path().join("localrunner-hook.log")
}

fn log_lines(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

struct Broker {
    listener: IpcListener,
}

struct Conn {
    t: Box<dyn Transport>,
}

impl Broker {
    async fn listen(layout: &Layout) -> Broker {
        layout.prepare_ipc().unwrap();
        let listener = IpcListener::bind(&layout.broker_ipc(), IpcAccess::OwnerOnly)
            .await
            .expect("broker IPC");
        Broker { listener }
    }

    async fn accept(&self) -> Conn {
        let conn = Conn {
            t: self.listener.accept().await.expect("a connection"),
        };
        match conn.recv().await {
            HubToBroker::Hello(h) => assert!(h.capabilities.is_none(), "{h:?}"),
            other => panic!("the first message is {other:?}"),
        }
        conn.send(BrokerToHub::Welcome(Welcome {
            version: PROTOCOL_VERSION,
            zone: None,
            heartbeat_s: HEARTBEAT_INTERVAL_S,
            broker_lost_kill_s: None,
            broker_version: None,
        }))
        .await;
        conn
    }
}

impl Conn {
    async fn recv(&self) -> HubToBroker {
        loop {
            let frame = self.t.recv().await.expect("a frame of the hook");
            let msg: HubToBroker = lr_proto::decode(frame.as_bytes()).expect("a hub message");
            if msg != HubToBroker::Heartbeat {
                return msg;
            }
        }
    }

    async fn send(&self, msg: BrokerToHub) {
        self.t.send(Frame::json(&msg).unwrap()).await.unwrap();
    }

    async fn expect_acquire(&self, name: &str) {
        assert_eq!(
            self.recv().await,
            HubToBroker::SlotAcquire(SlotAcquire { name: name.into() })
        );
    }
}

async fn until_sleepers(clock: &ManualClock, count: usize) {
    for _ in 0..YIELDS {
        if clock.sleepers() == count {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!(
        "waited for exactly {count} sleepers, saw {}",
        clock.sleepers()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acquire_prints_granted_and_exits_zero() {
    let dir = TempDir::new("slot-granted");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let broker = Broker::listen(&layout).await;
    let clock = ManualClock::new(START);
    let until = at(6 * 3600);
    let side = async {
        let conn = broker.accept().await;
        conn.expect_acquire("ci").await;
        conn.send(BrokerToHub::SlotGranted(SlotGranted {
            name: "ci".into(),
            expires_at: until,
        }))
        .await;
        conn
    };
    let (out, _conn) =
        bounded(async { tokio::join!(acquire_with(&clock, &layout, "ci", None, &log), side) })
            .await;
    assert_eq!(
        out,
        Hooked {
            code: 0,
            stdout: vec![format!("slot granted until {}", format_time(until))],
            stderr: vec![],
        }
    );
    assert!(log_lines(&log).is_empty(), "{:?}", log_lines(&log));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acquire_with_an_unreachable_broker_exits_zero_and_logs() {
    let dir = TempDir::new("slot-unreachable");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let clock = ManualClock::new(START);
    let out = bounded(acquire_with(&clock, &layout, "ci", None, &log)).await;
    assert_eq!(out.code, 0);
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    let lines = log_lines(&log);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("slot acquire ci")
            && lines[0].contains("cannot be reached")
            && lines[0].contains("without a slot"),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acquire_with_an_unknown_name_exits_zero_and_logs_the_denial() {
    let dir = TempDir::new("slot-denied");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let broker = Broker::listen(&layout).await;
    let clock = ManualClock::new(START);
    let denial = "no unmanaged runner ci is registered at the broker; register it: localrunner unmanaged add ci";
    let side = async {
        let conn = broker.accept().await;
        conn.expect_acquire("ci").await;
        conn.send(BrokerToHub::SlotDenied(SlotDenied {
            name: "ci".into(),
            message: denial.into(),
        }))
        .await;
        conn
    };
    let (out, _conn) =
        bounded(async { tokio::join!(acquire_with(&clock, &layout, "ci", None, &log), side) })
            .await;
    assert_eq!(out.code, 0);
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    let lines = log_lines(&log);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(denial), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acquire_exits_one_after_max_wait_and_sends_a_release() {
    let dir = TempDir::new("slot-max-wait");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let broker = Broker::listen(&layout).await;
    let clock = ManualClock::new(START);
    let side = async {
        let conn = broker.accept().await;
        conn.expect_acquire("ci").await;
        clock.wait_for_sleepers_within(3, YIELDS).await.unwrap();
        clock.advance(Duration::from_secs(30));
        assert_eq!(
            conn.recv().await,
            HubToBroker::SlotRelease(SlotRelease { name: "ci".into() })
        );
        conn.send(BrokerToHub::SlotReleased(SlotReleased {
            name: "ci".into(),
            held: false,
        }))
        .await;
        conn
    };
    let wait = Some(Duration::from_secs(30));
    let (out, _conn) =
        bounded(async { tokio::join!(acquire_with(&clock, &layout, "ci", wait, &log), side) })
            .await;
    let text = "no slot within 30s: the pool stays busy";
    assert_eq!(
        out,
        Hooked {
            code: 1,
            stdout: vec![],
            stderr: vec![text.into()],
        }
    );
    let lines = log_lines(&log);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].ends_with(text), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acquire_reconnects_after_the_broker_drops_the_connection() {
    let dir = TempDir::new("slot-reconnect");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let broker = Broker::listen(&layout).await;
    let clock = ManualClock::new(START);
    let until = at(6 * 3600);
    let side = async {
        let first = broker.accept().await;
        first.expect_acquire("ci").await;
        first.t.close().await;
        until_sleepers(&clock, 1).await;
        clock.advance(Duration::from_secs(1));
        let second = broker.accept().await;
        assert_eq!(clock.now(), at(1), "the first retry comes after 1 s");
        second.expect_acquire("ci").await;
        second
            .send(BrokerToHub::SlotGranted(SlotGranted {
                name: "ci".into(),
                expires_at: until,
            }))
            .await;
        second
    };
    let (out, _conn) =
        bounded(async { tokio::join!(acquire_with(&clock, &layout, "ci", None, &log), side) })
            .await;
    assert_eq!(out.code, 0);
    assert_eq!(
        out.stdout,
        vec![format!("slot granted until {}", format_time(until))]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acquire_gives_up_after_sixty_seconds_without_contact() {
    let dir = TempDir::new("slot-give-up");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let broker = Broker::listen(&layout).await;
    let clock = ManualClock::new(START);
    let side = async {
        let conn = broker.accept().await;
        conn.expect_acquire("ci").await;
        conn.t.close().await;
        broker.listener.closed().await;
        until_sleepers(&clock, 1).await;
        loop {
            clock.wait_for_sleepers_within(1, YIELDS).await.unwrap();
            clock.advance(Duration::from_secs(1));
        }
    };
    let out = bounded(async {
        tokio::select! {
            out = acquire_with(&clock, &layout, "ci", None, &log) => out,
            _ = side => unreachable!(),
        }
    })
    .await;
    assert_eq!(
        clock.now(),
        at(60),
        "it gives up 60 s after the last contact"
    );
    assert_eq!(out.code, 0);
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    let lines = log_lines(&log);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("slot acquire ci")
            && lines[0].contains("60 s")
            && lines[0].contains("without a slot"),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn release_exits_zero_when_the_broker_is_gone() {
    let dir = TempDir::new("slot-release-gone");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let clock = ManualClock::new(START);
    let out = bounded(release_with(&clock, &layout, "ci", &log)).await;
    assert_eq!(out, Hooked::default());
    let lines = log_lines(&log);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("slot release ci") && lines[0].contains("cannot be reached"),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn release_sends_the_release_and_prints_nothing() {
    let dir = TempDir::new("slot-release");
    let layout = layout(&dir);
    let log = log_of(&dir);
    let broker = Broker::listen(&layout).await;
    let clock = ManualClock::new(START);
    let side = async {
        let conn = broker.accept().await;
        assert_eq!(
            conn.recv().await,
            HubToBroker::SlotRelease(SlotRelease { name: "ci".into() })
        );
        conn.send(BrokerToHub::SlotReleased(SlotReleased {
            name: "ci".into(),
            held: true,
        }))
        .await;
        conn
    };
    let (out, _conn) =
        bounded(async { tokio::join!(release_with(&clock, &layout, "ci", &log), side) }).await;
    assert_eq!(out, Hooked::default());
    assert!(log_lines(&log).is_empty(), "{:?}", log_lines(&log));
}
