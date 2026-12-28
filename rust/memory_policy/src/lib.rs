//! Rust code compiled to WebAssembly for the Memory Saver extension.
//! The JS adapter only reads Chromium tab metadata and performs tabs.discard().

pub const FLAG_ACTIVE: u32 = 1 << 0;
pub const FLAG_PINNED: u32 = 1 << 1;
pub const FLAG_AUDIBLE: u32 = 1 << 2;
pub const FLAG_DISCARDED: u32 = 1 << 3;
pub const FLAG_PROTECTED_URL: u32 = 1 << 4;

const PROTECTED_FLAGS: u32 =
    FLAG_ACTIVE | FLAG_PINNED | FLAG_AUDIBLE | FLAG_DISCARDED | FLAG_PROTECTED_URL;

pub fn is_discard_candidate(now_seconds: u32, last_accessed_seconds: u32, inactive_seconds: u32, flags: u32) -> bool {
    if flags & PROTECTED_FLAGS != 0 || last_accessed_seconds == 0 {
        return false;
    }
    now_seconds.saturating_sub(last_accessed_seconds) >= inactive_seconds
}

#[no_mangle]
pub extern "C" fn should_discard(now_seconds: u32, last_accessed_seconds: u32, inactive_seconds: u32, flags: u32) -> u32 {
    u32::from(is_discard_candidate(now_seconds, last_accessed_seconds, inactive_seconds, flags))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discards_old_inactive_tabs() {
        assert!(is_discard_candidate(10_000, 9_000, 600, 0));
    }
    #[test]
    fn preserves_recent_tabs() {
        assert!(!is_discard_candidate(10_000, 9_500, 600, 0));
    }
    #[test]
    fn protects_active_pinned_audible_discarded_and_internal_tabs() {
        for flag in [FLAG_ACTIVE, FLAG_PINNED, FLAG_AUDIBLE, FLAG_DISCARDED, FLAG_PROTECTED_URL] {
            assert!(!is_discard_candidate(10_000, 1_000, 60, flag));
        }
    }
    #[test]
    fn protects_missing_timestamps_and_future_values() {
        assert!(!is_discard_candidate(10_000, 0, 60, 0));
        assert!(!is_discard_candidate(10, 20, 1, 0));
    }
}
