//! A matching suffix cannot identify a file. A replacement board can have
//! different gold and orders and still end in thousands of unchanged bytes.

use std::fs::Metadata;
use std::time::SystemTime;

const TAIL: usize = 4096;

pub(super) struct Prefix {
    version: Version,
    from: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Version {
    #[cfg(unix)]
    file: (u64, u64),
    #[cfg(not(unix))]
    file: Option<SystemTime>,
    #[cfg(unix)]
    changed: (i64, i64),
    modified: Option<SystemTime>,
}

impl Version {
    pub(super) fn of(info: &Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            #[cfg(unix)]
            file: (info.dev(), info.ino()),
            #[cfg(not(unix))]
            file: info.created().ok(),
            #[cfg(unix)]
            changed: (info.ctime(), info.ctime_nsec()),
            modified: info.modified().ok(),
        }
    }

    /// Locate the bytes to recheck once per new record. Do not search a
    /// long board for line boundaries again for each refusal reader.
    pub(super) fn keep(self, text: &str) -> Prefix {
        let tail = text.len().saturating_sub(TAIL);
        let from = if tail == 0 {
            0
        } else {
            // Writes can share a timestamp, especially on filesystems with
            // one-second resolution. Always compare a standalone board in full.
            // For coarse timestamps include the journal's entire last record.
            let body = text.strip_suffix('\n').unwrap_or(text).as_bytes();
            let precise = self
                .modified
                .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                .is_some_and(|d| d.subsec_nanos() != 0);
            if precise && memchr::memchr(b'\n', body).is_some() {
                tail
            } else {
                memchr::memrchr(b'\n', body).map_or(0, |i| (i + 1).min(tail))
            }
        };
        Prefix {
            version: self,
            from,
        }
    }
}

impl Prefix {
    /// A different file has no trusted prefix. A write without growth may
    /// have changed any earlier line. On growth, check the end of the
    /// previous text under the host's append-only contract.
    pub(super) fn check_from(&self, now: Version, text: &str, len: u64) -> Option<usize> {
        let have = text.len() as u64;
        if self.version.file != now.file || len < have {
            return None;
        }
        if len > have {
            return text
                .ends_with('\n')
                .then_some(text.len().saturating_sub(TAIL));
        }
        (self.version == now).then_some(self.from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subsecond_timestamp_can_repeat_between_writes_of_one_board() {
        let info = std::fs::metadata(std::env::temp_dir()).unwrap();
        let mut version = Version::of(&info);
        version.modified = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_nanos(1));
        let board = "x".repeat(5000) + "\n";
        assert_eq!(
            version
                .keep(&board)
                .check_from(version, &board, board.len() as u64),
            Some(0)
        );

        let log = "{}\n".to_owned() + &board;
        let len = log.len() as u64;
        assert_eq!(
            version.keep(&log).check_from(version, &log, len),
            Some(log.len() - 4096)
        );
        version.modified = Some(SystemTime::UNIX_EPOCH);
        assert_eq!(version.keep(&log).check_from(version, &log, len), Some(3));
        assert_eq!(
            version.keep(&log).check_from(version, &log, len + 1),
            Some(log.len() - 4096)
        );
    }
}
