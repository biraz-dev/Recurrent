//! Long work done a step at a time, on the thread that asks for it.
//!
//! A piece of work too long for one frame (a sound bed's synthesis, a
//! level's plan, a sheet's paint) is written once, as an `async` block or
//! function with a [`pause`] wherever it may stop: every so many samples, between
//! the parts of a plan. [`Steps`] then runs it a step at a time, from one
//! pause to the next ([`Steps::step`]); [`now`] runs the same work through
//! at once. Either way it is the very same work, done in the same order on
//! the same data, so its result is the same to the bit; only where the
//! frames fall in it differs.
//!
//! Nothing here waits on anything else, and nothing runs on another thread:
//! a pause only hands the step back to its caller. So it behaves the same
//! on the web (one thread) as anywhere else.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use bevy::platform::cell::SyncCell;

/// Work begun and not yet done, run a step at a time. (Only ever touched
/// through `&mut`, so it may be kept in a resource whatever it holds.)
pub struct Steps<T> {
    work: SyncCell<Pin<Box<dyn Future<Output = T> + Send>>>,
}

impl<T> Steps<T> {
    /// `work`, not yet begun.
    pub fn new(work: impl Future<Output = T> + Send + 'static) -> Self {
        Steps {
            work: SyncCell::new(Box::pin(work)),
        }
    }

    /// Run on to the next pause: its result once it is done.
    pub fn step(&mut self) -> Option<T> {
        match self
            .work
            .get()
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(done) => Some(done),
            Poll::Pending => None,
        }
    }
}

/// Do `work` at once, pauses and all.
pub fn now<T>(work: impl Future<Output = T>) -> T {
    let mut work = std::pin::pin!(work);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(done) = work.as_mut().poll(&mut cx) {
            return done;
        }
    }
}

/// A place where work run by [`Steps`] may stop until the next step.
pub fn pause() -> Pause {
    Pause(false)
}

/// See [`pause`].
pub struct Pause(bool);

impl Future for Pause {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            Poll::Pending
        }
    }
}

/// A pause every `every` turns of a loop: `tick(i).await` at the top of
/// turn `i` stops before turns `every`, `2 * every`, ... (never before the
/// first).
pub async fn tick(i: usize, every: usize) {
    if i > 0 && i.is_multiple_of(every.max(1)) {
        pause().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn count(to: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for i in 0..to {
            tick(i, 3).await;
            out.push(i);
        }
        out
    }

    #[test]
    fn work_in_steps_is_the_work_done_at_once() {
        let mut steps = Steps::new(count(10));
        let mut taken = 1;
        let stepped = loop {
            if let Some(done) = steps.step() {
                break done;
            }
            taken += 1;
        };
        assert_eq!(stepped, now(count(10)));
        // A pause before turns 3, 6 and 9: four steps.
        assert_eq!(taken, 4);
    }
}
