use super::*;
use std::future::Future;
use std::path::PathBuf;
use std::task::{Context, Wake, Waker};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Default)]
struct WheelState {
    starts: usize,
    complete: bool,
    complete_on_start: bool,
    fail_start: bool,
    wakers: Vec<Waker>,
}

struct FakeWheel(Arc<Mutex<WheelState>>);

impl FakeWheel {
    fn new(complete_on_start: bool) -> Self {
        Self(Arc::new(Mutex::new(WheelState {
            complete_on_start,
            ..Default::default()
        })))
    }

    fn finish(&self) {
        let wakers = {
            let mut state = self.0.lock().unwrap();
            state.complete = true;
            std::mem::take(&mut state.wakers)
        };
        for waker in wakers {
            waker.wake();
        }
    }
}

impl SpinWheel for FakeWheel {
    fn start_spin(&self) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        state.starts += 1;
        if state.fail_start {
            return Err("start failed".into());
        }
        if state.complete_on_start {
            state.complete = true;
        }
        Ok(())
    }

    fn is_complete(&self) -> bool {
        self.0.lock().unwrap().complete
    }

    fn completed(&self) -> CompletionFuture<'_> {
        let shared = self.0.clone();
        Box::pin(std::future::poll_fn(move |cx| {
            let mut state = shared.lock().unwrap();
            if state.complete {
                Poll::Ready(())
            } else {
                if !state.wakers.iter().any(|w| w.will_wake(cx.waker())) {
                    state.wakers.push(cx.waker().clone());
                }
                Poll::Pending
            }
        }))
    }
}

#[derive(Default)]
struct StageBehavior {
    impact_during_push: bool,
    duplicate_impact: bool,
    fail_step: Option<&'static str>,
    cancel_during_enter: bool,
    complete_wheel_during_walk: bool,
    block_walk_until_cancelled: bool,
}

#[derive(Default)]
struct StageState {
    order: Vec<&'static str>,
    impact: Option<ImpactHandler>,
    aborts: usize,
    walk_cancelled: bool,
}

struct FakeStage {
    shared: Arc<Mutex<StageState>>,
    behavior: StageBehavior,
    wheel: Arc<FakeWheel>,
}

impl FakeStage {
    fn step(&self, name: &'static str, token: CancellationToken) -> StageFuture<'_> {
        let shared = self.shared.clone();
        let behavior = StageBehavior {
            impact_during_push: self.behavior.impact_during_push,
            duplicate_impact: self.behavior.duplicate_impact,
            fail_step: self.behavior.fail_step,
            cancel_during_enter: self.behavior.cancel_during_enter,
            complete_wheel_during_walk: self.behavior.complete_wheel_during_walk,
            block_walk_until_cancelled: self.behavior.block_walk_until_cancelled,
        };
        let wheel = self.wheel.clone();
        Box::pin(async move {
            shared.lock().unwrap().order.push(name);
            if name == "push" && behavior.impact_during_push {
                let callback = shared.lock().unwrap().impact.clone();
                if let Some(callback) = callback {
                    callback();
                    if behavior.duplicate_impact {
                        callback();
                    }
                }
            }
            if name == "enter" && behavior.cancel_during_enter {
                token.cancel();
            }
            if name == "walk" && behavior.complete_wheel_during_walk {
                wheel.finish();
            }
            if name == "walk" && behavior.block_walk_until_cancelled {
                token.cancelled().await;
                shared.lock().unwrap().walk_cancelled = true;
            }
            if name == "wait" {
                wheel.finish();
            }
            if name == "abort" {
                shared.lock().unwrap().aborts += 1;
            }
            if behavior.fail_step == Some(name) {
                Err("stage failed".into())
            } else {
                Ok(())
            }
        })
    }
}

impl MascotStage for FakeStage {
    fn set_impact_handler(&self, handler: Option<ImpactHandler>) {
        self.shared.lock().unwrap().impact = handler;
    }
    fn enter(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("enter", token)
    }
    fn reach(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("reach", token)
    }
    fn push(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("push", token)
    }
    fn walk_away(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("walk", token)
    }
    fn wait(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("wait", token)
    }
    fn react(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("react", token)
    }
    fn exit(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("exit", token)
    }
    fn abort(&self, token: CancellationToken) -> StageFuture<'_> {
        self.step("abort", token)
    }
}

#[test]
fn starts_on_impact_and_reveals_after_wheel_completion() {
    let wheel = Arc::new(FakeWheel::new(false));
    let shared = Arc::new(Mutex::new(StageState::default()));
    let stage = Arc::new(FakeStage {
        shared: shared.clone(),
        wheel: wheel.clone(),
        behavior: StageBehavior {
            impact_during_push: true,
            ..Default::default()
        },
    });
    let reveal_order = shared.clone();
    let sequence = SpinSequence::new(
        stage,
        wheel.clone(),
        Arc::new(move || {
            reveal_order.lock().unwrap().order.push("reveal");
        }),
    );
    block_on(sequence.run(CancellationToken::new())).unwrap();

    assert_eq!(wheel.0.lock().unwrap().starts, 1);
    assert_eq!(
        shared.lock().unwrap().order,
        ["enter", "reach", "push", "walk", "wait", "reveal", "react", "exit"]
    );
    assert_eq!(sequence.state(), SpinSequenceState::Done);
}

#[test]
fn repeated_impact_and_stage_failures_do_not_suppress_spin() {
    let wheel = Arc::new(FakeWheel::new(true));
    let shared = Arc::new(Mutex::new(StageState::default()));
    let stage = Arc::new(FakeStage {
        shared,
        wheel: wheel.clone(),
        behavior: StageBehavior {
            impact_during_push: true,
            duplicate_impact: true,
            fail_step: Some("reach"),
            ..Default::default()
        },
    });
    let sequence = SpinSequence::new(stage, wheel.clone(), Arc::new(|| {}));
    block_on(sequence.run(CancellationToken::new())).unwrap();
    assert_eq!(wheel.0.lock().unwrap().starts, 1);
    assert_eq!(sequence.state(), SpinSequenceState::Done);
}

#[test]
fn cancellation_aborts_and_sequence_cannot_run_twice() {
    let wheel = Arc::new(FakeWheel::new(false));
    let shared = Arc::new(Mutex::new(StageState::default()));
    let stage = Arc::new(FakeStage {
        shared: shared.clone(),
        wheel: wheel.clone(),
        behavior: StageBehavior {
            cancel_during_enter: true,
            ..Default::default()
        },
    });
    let sequence = SpinSequence::new(stage, wheel, Arc::new(|| {}));
    assert_eq!(
        block_on(sequence.run(CancellationToken::new())),
        Err(SpinSequenceError::Cancelled)
    );
    assert_eq!(sequence.state(), SpinSequenceState::Aborted);
    assert_eq!(shared.lock().unwrap().aborts, 1);
    assert_eq!(
        block_on(sequence.run(CancellationToken::new())),
        Err(SpinSequenceError::AlreadyRun)
    );
}

#[test]
fn completed_wheel_cancels_a_blocked_walk() {
    let wheel = Arc::new(FakeWheel::new(false));
    let shared = Arc::new(Mutex::new(StageState::default()));
    let stage = Arc::new(FakeStage {
        shared: shared.clone(),
        wheel: wheel.clone(),
        behavior: StageBehavior {
            impact_during_push: true,
            complete_wheel_during_walk: true,
            block_walk_until_cancelled: true,
            ..Default::default()
        },
    });
    let sequence = SpinSequence::new(stage, wheel, Arc::new(|| {}));
    block_on(sequence.run(CancellationToken::new())).unwrap();
    assert!(shared.lock().unwrap().walk_cancelled);
}

#[test]
fn sequence_states_match_shared_fixture() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("spin_sequence.json");
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let expected = value["normalSequenceOrder"]
        .as_array()
        .unwrap()
        .iter()
        .map(|state| state.as_str().unwrap())
        .collect::<Vec<_>>();
    let actual = NORMAL_SEQUENCE_ORDER
        .iter()
        .copied()
        .map(state_name)
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

fn state_name(state: SpinSequenceState) -> &'static str {
    match state {
        SpinSequenceState::Idle => "Idle",
        SpinSequenceState::Enter => "Enter",
        SpinSequenceState::Reach => "Reach",
        SpinSequenceState::Push => "Push",
        SpinSequenceState::WalkAway => "WalkAway",
        SpinSequenceState::Wait => "Wait",
        SpinSequenceState::Reveal => "Reveal",
        SpinSequenceState::React => "React",
        SpinSequenceState::Exit => "Exit",
        SpinSequenceState::Done => "Done",
        SpinSequenceState::Aborted => "Aborted",
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWake(thread::Thread);
    impl Wake for ThreadWake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWake(thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        assert!(Instant::now() < deadline, "test future timed out");
        thread::park_timeout(Duration::from_millis(50));
    }
}
