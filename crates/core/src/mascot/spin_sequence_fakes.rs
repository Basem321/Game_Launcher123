//! Shared fake wheel/stage fixtures for the spin sequence tests.

use super::*;
use std::task::Waker;

#[derive(Default)]
pub(super) struct WheelState {
    pub(super) starts: usize,
    complete: bool,
    complete_on_start: bool,
    fail_start: bool,
    wakers: Vec<Waker>,
}

pub(super) struct FakeWheel(pub(super) Arc<Mutex<WheelState>>);

impl FakeWheel {
    pub(super) fn new(complete_on_start: bool) -> Self {
        Self(Arc::new(Mutex::new(WheelState {
            complete_on_start,
            ..Default::default()
        })))
    }

    pub(super) fn finish(&self) {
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
pub(super) struct StageBehavior {
    pub(super) impact_during_push: bool,
    pub(super) duplicate_impact: bool,
    pub(super) fail_step: Option<&'static str>,
    pub(super) cancel_during_enter: bool,
    pub(super) complete_wheel_during_walk: bool,
    pub(super) block_walk_until_cancelled: bool,
}

#[derive(Default)]
pub(super) struct StageState {
    pub(super) order: Vec<&'static str>,
    impact: Option<ImpactHandler>,
    pub(super) aborts: usize,
    pub(super) walk_cancelled: bool,
}

pub(super) struct FakeStage {
    pub(super) shared: Arc<Mutex<StageState>>,
    pub(super) behavior: StageBehavior,
    pub(super) wheel: Arc<FakeWheel>,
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
