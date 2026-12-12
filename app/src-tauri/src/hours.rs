//! "仅在设定时段索引" (Settings → 索引). Adapted from DigUp-RS `shell/src-tauri/src/hours.rs`
//! (commit 47fcd20, MIT, Copyright (c) 2026 Abdur Rahim), itself after DigUp's `IndexHours`: files are read only
//! between two times of day, and what changed meanwhile is picked up when they begin; search works at any hour.
//! The clock is looked at every half minute (`main.rs`), so sleep and clock changes need nothing of their own.
//!
//! Differences from DigUp-RS: Windows' clock only; the hold is apart from the person's own pause (DigUp stops its
//! helper process for both); the times are checked before they are kept.

use serde::{Deserialize, Serialize};

/// From `start` to `end`, minutes since midnight, across midnight when `end` comes first. The same two: any hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hours {
    pub start: u32,
    pub end: u32,
}

impl Default for Hours {
    /// 01:00–07:00 (DigUp's default): the night, when a computer that's left on has nothing else to do.
    fn default() -> Hours {
        Hours { start: 60, end: 420 }
    }
}

impl Hours {
    /// The hours as given, or an error in the words the settings page shows.
    pub fn checked(start: u32, end: u32) -> Result<Hours, String> {
        if start >= 1440 || end >= 1440 {
            return Err(crate::locale::text("时间无效。", "Invalid time.", "時刻が正しくありません。", "時間無效。", "時間無效。").into());
        }
        Ok(Hours { start, end })
    }

    pub fn contains(self, minute: u32) -> bool {
        let (start, end, minute) = (self.start % 1440, self.end % 1440, minute % 1440);
        if start == end {
            true
        } else if start < end {
            (start..end).contains(&minute)
        } else {
            minute >= start || minute < end
        }
    }
}

/// Minutes since midnight now, on this computer's clock.
#[cfg(windows)]
pub fn now() -> u32 {
    // SAFETY: GetLocalTime only fills in the SYSTEMTIME it returns.
    let time = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    u32::from(time.wHour) * 60 + u32::from(time.wMinute)
}

#[cfg(not(windows))]
pub fn now() -> u32 {
    // SeekGrain targets Windows only; elsewhere this keeps the crate compiling (UTC).
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    ((seconds / 60) % 1440) as u32
}

/// "01:00"
pub fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute % 1440 / 60, minute % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours() {
        let night = Hours::default();
        assert!(night.contains(60) && night.contains(419) && !night.contains(420) && !night.contains(59));
        let across = Hours { start: 22 * 60, end: 6 * 60 };
        assert!(across.contains(23 * 60) && across.contains(0) && across.contains(5 * 60 + 59) && !across.contains(12 * 60));
        assert!(Hours { start: 300, end: 300 }.contains(0));
        assert_eq!(clock(60), "01:00");
        assert_eq!(clock(22 * 60 + 5), "22:05");
        assert!(now() < 1440);
        assert!(Hours::checked(1440, 0).is_err());
        assert_eq!(Hours::checked(0, 1439), Ok(Hours { start: 0, end: 1439 }));
    }
}
