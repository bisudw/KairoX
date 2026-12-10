//! Write-ahead log.
//!
//! Current state (from the kairos-rs prototype): one append-only JSON-lines
//! file, flushed after every append and replayed on open. A torn last line
//! after a crash is skipped.
//!
//! Phase 1 target (docs/architecture.md, "Local buffering"): binary 64 MB
//! segments with a CRC per record, group commit (fsync about every 10 ms),
//! circuit breaker and capped-rate replay into Cassandra, disk budget with
//! backpressure. Connectors reuse this crate for store-and-forward.

use serde::{Serialize, de::DeserializeOwned};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Wal {
    path: PathBuf,
    writer: Mutex<BufWriter<File>>,
}

impl Wal {
    /// Open (or create) the log at `path`, returning it with every record
    /// already in it, oldest first.
    pub fn open<T: DeserializeOwned>(path: &Path) -> io::Result<(Self, Vec<T>)> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut records = Vec::new();
        if path.exists() {
            let reader = BufReader::new(File::open(path)?);
            for (i, line) in reader.lines().enumerate() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<T>(&line) {
                    Ok(r) => records.push(r),
                    Err(e) => tracing::warn!(line = i + 1, error = %e, "wal record skipped"),
                }
            }
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        // Terminate a torn last line so the next record starts on a fresh line.
        let len = file.metadata()?.len();
        if len > 0 {
            use std::io::{Read, Seek, SeekFrom};
            let mut last = [0u8; 1];
            let mut r = File::open(path)?;
            r.seek(SeekFrom::Start(len - 1))?;
            r.read_exact(&mut last)?;
            if last[0] != b'\n' {
                file.write_all(b"\n")?;
            }
        }
        Ok((Wal { path: path.to_path_buf(), writer: Mutex::new(BufWriter::new(file)) }, records))
    }

    /// Append records and flush them to the OS before returning.
    ///
    /// TODO(phase 1): fsync with group commit before acknowledging the client.
    pub fn append<T: Serialize>(&self, records: &[T]) -> io::Result<()> {
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        for r in records {
            serde_json::to_writer(&mut *w, r)?;
            w.write_all(b"\n")?;
        }
        w.flush()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replays_and_skips_torn_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.wal");
        {
            let (wal, old) = Wal::open::<(i64, f64)>(&path).unwrap();
            assert!(old.is_empty());
            wal.append(&[(1, 1.5), (2, 2.5)]).unwrap();
        }
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"[3, 3.").unwrap();
        {
            let (wal, old) = Wal::open::<(i64, f64)>(&path).unwrap();
            assert_eq!(old, vec![(1, 1.5), (2, 2.5)]);
            wal.append(&[(4, 4.5)]).unwrap();
        }
        let (_, old) = Wal::open::<(i64, f64)>(&path).unwrap();
        assert_eq!(old, vec![(1, 1.5), (2, 2.5), (4, 4.5)]);
    }
}
