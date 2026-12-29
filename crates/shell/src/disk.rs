// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The end of the program waits for what the interface has handed over to be written, see `smooth_core::writer`.
use smooth_core::writer::DISK;
use std::time::Duration;

/// So long the end of the program waits for the disk. Windows itself gives a program five seconds when it shuts down.
const PATIENCE: Duration = Duration::from_secs(8);
const SHUTDOWN: Duration = Duration::from_secs(3);

/// Before the program ends, or another copy reads all of it.
pub fn finish() -> bool {
    let all = DISK.finish(PATIENCE);
    if !all {
        crate::trace::late("the disk did not take everything");
    }
    all
}
pub fn finish_for_shutdown() {
    DISK.finish(SHUTDOWN);
}
