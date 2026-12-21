//! Shared state for the Tauri commands.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tuxforge_core::SystemContext;

/// What the commands see. The context lives behind a `Mutex` because `refresh`
/// replaces it after a settings change, and behind an `Arc` so long-running
/// tasks can keep working on a snapshot of the system.
pub struct AppState {
    ctx: Mutex<Option<Arc<SystemContext>>>,
    /// Set by `cancel_operation`; long operations check it between modules.
    cancelled: AtomicBool,
    /// Populated when detection failed (missing permissions, exotic container).
    error: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(ctx: Arc<SystemContext>) -> Self {
        Self {
            ctx: Mutex::new(Some(ctx)),
            cancelled: AtomicBool::new(false),
            error: Mutex::new(None),
        }
    }

    /// The app still starts when detection fails, so the window can show the
    /// error instead of silently refusing to open.
    pub fn unavailable(reason: String) -> Self {
        Self {
            ctx: Mutex::new(None),
            cancelled: AtomicBool::new(false),
            error: Mutex::new(Some(reason)),
        }
    }

    pub fn replace(&self, ctx: Arc<SystemContext>) {
        *self.ctx.lock().expect("state poisoned") = Some(ctx);
        *self.error.lock().expect("state poisoned") = None;
    }

    /// Clone the `Arc` so callers do not hold the lock across `.await`.
    pub fn context(&self) -> Result<Arc<SystemContext>, String> {
        self.ctx
            .lock()
            .map_err(|_| "state poisoned".to_string())?
            .clone()
            .ok_or_else(|| self.error_message())
    }

    pub fn error_message(&self) -> String {
        self.error
            .lock()
            .ok()
            .and_then(|error| error.clone())
            .unwrap_or_else(|| "system detection has not run yet".to_string())
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn reset_cancel(&self) {
        self.cancelled.store(false, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Detect the system again (after a config change or a manual refresh).
pub fn detect(config: tuxforge_core::config::Config) -> tuxforge_core::Result<SystemContext> {
    let executor = Arc::new(
        tuxforge_core::executor::RealExecutor::new(false).with_noninteractive_sudo(true),
    );
    SystemContext::with_executor(config, false, false, executor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Arc<SystemContext> {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("TUXFORGE_ROOT", dir.path());
        let ctx = SystemContext::detect(Default::default(), false, false).unwrap();
        Arc::new(ctx)
    }

    #[test]
    fn cancellation_flag_round_trips() {
        let state = AppState::new(sample());
        assert!(!state.is_cancelled());
        state.cancel();
        assert!(state.is_cancelled());
        state.reset_cancel();
        assert!(!state.is_cancelled());
    }

    #[test]
    fn unavailable_state_reports_the_reason() {
        let state = AppState::unavailable("no /proc".into());
        assert!(state.context().is_err());
        assert!(state.error_message().contains("no /proc"));
    }
}
