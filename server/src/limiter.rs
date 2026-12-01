//! Login attempts per address, counted before the password is checked so a burst sent at once is
//! held to the same five. Behind a proxy every request comes from the proxy, so the limit then
//! holds for everyone at once — still a brake on guessing, which is what it is for.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ATTEMPTS: u32 = 5;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Limiter {
    attempts: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

impl Limiter {
    /// Takes one attempt from the address's allowance; `false` once it is spent for this minute.
    pub(crate) fn attempt(&self, from: IpAddr) -> bool {
        let mut attempts = self.lock();
        let entry = attempts.entry(from).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= WINDOW {
            *entry = (0, Instant::now());
        }
        if entry.0 >= ATTEMPTS {
            return false;
        }
        entry.0 += 1;
        true
    }

    pub(crate) fn succeeded(&self, from: IpAddr) {
        self.lock().remove(&from);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<IpAddr, (u32, Instant)>> {
        self.attempts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
