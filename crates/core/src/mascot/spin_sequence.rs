use super::CancellationToken;
use std::future::{poll_fn, Future};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;

pub type StageFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;
pub type CompletionFuture<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
pub type ImpactHandler = Arc<dyn Fn() + Send + Sync>;
type StateListener = Arc<dyn Fn(SpinSequenceState) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinSequenceState {
    Idle,
    Enter,
    Reach,
    Push,
    WalkAway,
    Wait,
    Reveal,
    React,
    Exit,
    Done,
    Aborted,
}

pub const NORMAL_SEQUENCE_ORDER: &[SpinSequenceState] = &[
    SpinSequenceState::Enter,
    SpinSequenceState::Reach,
    SpinSequenceState::Push,
    SpinSequenceState::WalkAway,
    SpinSequenceState::Wait,
    SpinSequenceState::Reveal,
    SpinSequenceState::React,
    SpinSequenceState::Exit,
    SpinSequenceState::Done,
];

pub trait MascotStage: Send + Sync {
    fn set_impact_handler(&self, handler: Option<ImpactHandler>);
    fn enter(&self, token: CancellationToken) -> StageFuture<'_>;
    fn reach(&self, token: CancellationToken) -> StageFuture<'_>;
    fn push(&self, token: CancellationToken) -> StageFuture<'_>;
    fn walk_away(&self, token: CancellationToken) -> StageFuture<'_>;
    fn wait(&self, token: CancellationToken) -> StageFuture<'_>;
    fn react(&self, token: CancellationToken) -> StageFuture<'_>;
    fn exit(&self, token: CancellationToken) -> StageFuture<'_>;
    fn abort(&self, token: CancellationToken) -> StageFuture<'_>;
}

pub trait SpinWheel: Send + Sync {
    fn start_spin(&self) -> Result<(), String>;
    fn is_complete(&self) -> bool;
    fn completed(&self) -> CompletionFuture<'_>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinSequenceError {
    AlreadyRun,
    Cancelled,
}

pub struct SpinSequence {
    mascot: Arc<dyn MascotStage>,
    wheel: Arc<dyn SpinWheel>,
    reveal: Arc<dyn Fn() + Send + Sync>,
    state: Mutex<SpinSequenceState>,
    listeners: Mutex<Vec<StateListener>>,
    run_started: AtomicBool,
    spin_started: Arc<AtomicBool>,
    spin_failed: Arc<AtomicBool>,
}

impl SpinSequence {
    pub fn new(
        mascot: Arc<dyn MascotStage>,
        wheel: Arc<dyn SpinWheel>,
        reveal: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            mascot,
            wheel,
            reveal,
            state: Mutex::new(SpinSequenceState::Idle),
            listeners: Mutex::new(Vec::new()),
            run_started: AtomicBool::new(false),
            spin_started: Arc::new(AtomicBool::new(false)),
            spin_failed: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn state(&self) -> SpinSequenceState {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn on_state_changed<F>(&self, listener: F)
    where
        F: Fn(SpinSequenceState) + Send + Sync + 'static,
    {
        self.listeners
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Arc::new(listener));
    }

    pub async fn run(&self, cancellation: CancellationToken) -> Result<(), SpinSequenceError> {
        if self.run_started.swap(true, Ordering::AcqRel) {
            return Err(SpinSequenceError::AlreadyRun);
        }
        let wheel = self.wheel.clone();
        let started = self.spin_started.clone();
        let failed = self.spin_failed.clone();
        self.mascot.set_impact_handler(Some(Arc::new(move || {
            start_spin_once(&wheel, &started, &failed);
        })));

        let result = self.run_sequence(&cancellation).await;
        self.mascot.set_impact_handler(None);
        if result == Err(SpinSequenceError::Cancelled) {
            self.set_state(SpinSequenceState::Aborted);
            let _ = self.mascot.abort(CancellationToken::new()).await;
        }
        result
    }

    async fn run_sequence(
        &self,
        cancellation: &CancellationToken,
    ) -> Result<(), SpinSequenceError> {
        self.set_state(SpinSequenceState::Enter);
        let _ = self.mascot.enter(cancellation.clone()).await;
        self.check_cancelled(cancellation)?;
        self.set_state(SpinSequenceState::Reach);
        let _ = self.mascot.reach(cancellation.clone()).await;
        self.check_cancelled(cancellation)?;
        self.set_state(SpinSequenceState::Push);
        let _ = self.mascot.push(cancellation.clone()).await;
        self.check_cancelled(cancellation)?;

        self.start_spin_once();
        self.run_walk_away(cancellation).await?;
        self.wait_for_wheel(cancellation).await?;

        self.set_state(SpinSequenceState::Reveal);
        self.check_cancelled(cancellation)?;
        let _ = catch_unwind(AssertUnwindSafe(|| (self.reveal)()));
        self.set_state(SpinSequenceState::React);
        let _ = self.mascot.react(cancellation.clone()).await;
        self.check_cancelled(cancellation)?;
        self.set_state(SpinSequenceState::Exit);
        let _ = self.mascot.exit(cancellation.clone()).await;
        self.check_cancelled(cancellation)?;
        self.set_state(SpinSequenceState::Done);
        Ok(())
    }

    async fn run_walk_away(
        &self,
        cancellation: &CancellationToken,
    ) -> Result<(), SpinSequenceError> {
        self.set_state(SpinSequenceState::WalkAway);
        if self.spin_is_complete() {
            return Ok(());
        }
        let walk_token = CancellationToken::new();
        let mut walk = self.mascot.walk_away(walk_token.clone());
        let mut wheel = self.wheel.completed();
        let mut cancelled = Box::pin(cancellation.cancelled());
        enum Winner {
            Walk,
            Wheel,
            Cancelled,
        }
        let winner = poll_fn(|cx| {
            if walk.as_mut().poll(cx).is_ready() {
                return Poll::Ready(Winner::Walk);
            }
            if self.spin_failed.load(Ordering::Acquire) || wheel.as_mut().poll(cx).is_ready() {
                return Poll::Ready(Winner::Wheel);
            }
            if cancelled.as_mut().poll(cx).is_ready() {
                return Poll::Ready(Winner::Cancelled);
            }
            Poll::Pending
        })
        .await;

        match winner {
            Winner::Walk => Ok(()),
            Winner::Wheel => {
                walk_token.cancel();
                let _ = walk.await;
                Ok(())
            }
            Winner::Cancelled => {
                walk_token.cancel();
                let _ = walk.await;
                Err(SpinSequenceError::Cancelled)
            }
        }
    }

    async fn wait_for_wheel(
        &self,
        cancellation: &CancellationToken,
    ) -> Result<(), SpinSequenceError> {
        if self.spin_is_complete() {
            return Ok(());
        }
        self.set_state(SpinSequenceState::Wait);
        let wait_token = CancellationToken::new();
        let mut wait = self.mascot.wait(wait_token.clone());
        let mut wheel = self.wheel.completed();
        let mut cancelled = Box::pin(cancellation.cancelled());
        let mut wait_finished = false;
        let wheel_ready = poll_fn(|cx| {
            if !wait_finished && wait.as_mut().poll(cx).is_ready() {
                wait_finished = true;
            }
            if self.spin_failed.load(Ordering::Acquire) || wheel.as_mut().poll(cx).is_ready() {
                return Poll::Ready(true);
            }
            if cancelled.as_mut().poll(cx).is_ready() {
                return Poll::Ready(false);
            }
            Poll::Pending
        })
        .await;
        wait_token.cancel();
        if !wait_finished {
            let _ = wait.await;
        }
        if wheel_ready {
            Ok(())
        } else {
            Err(SpinSequenceError::Cancelled)
        }
    }

    fn start_spin_once(&self) {
        start_spin_once(&self.wheel, &self.spin_started, &self.spin_failed);
    }

    fn spin_is_complete(&self) -> bool {
        self.spin_started.load(Ordering::Acquire)
            && (self.spin_failed.load(Ordering::Acquire) || self.wheel.is_complete())
    }

    fn check_cancelled(&self, cancellation: &CancellationToken) -> Result<(), SpinSequenceError> {
        if cancellation.is_cancelled() {
            Err(SpinSequenceError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn set_state(&self, state: SpinSequenceState) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
        let listeners = self
            .listeners
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for listener in listeners {
            let _ = catch_unwind(AssertUnwindSafe(|| listener(state)));
        }
    }
}

fn start_spin_once(wheel: &Arc<dyn SpinWheel>, started: &AtomicBool, failed: &AtomicBool) {
    if started
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
        && wheel.start_spin().is_err()
    {
        failed.store(true, Ordering::Release);
    }
}

#[cfg(test)]
#[path = "spin_sequence_fakes.rs"]
mod fakes;

#[cfg(test)]
#[path = "spin_sequence_tests.rs"]
mod tests;
