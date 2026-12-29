use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreRecord {
    pub mode: String,
    pub score: u32,
    pub hits: u32,
    pub shots: u32,
    pub accuracy: f32,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ModeStats {
    pub high_score: u32,
    pub avg_score: f32,
    pub runs: usize,
}

/// Resolves `scores.json` alongside the running executable, independent of CWD.
pub fn scores_file_path() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            return dir.join("scores.json");
        }
    }
    PathBuf::from("scores.json")
}

#[derive(Debug, Default)]
pub struct ScoreStore {
    records: Vec<ScoreRecord>,
    corrupt_source: bool,
}

impl ScoreStore {
    pub fn load() -> Self {
        let path = scores_file_path();
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        let raw = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(err) => {
                if err.kind() != std::io::ErrorKind::NotFound {
                    eprintln!(
                        "warn: failed to read score file '{}': {err}; starting empty.",
                        path.display()
                    );
                }
                return Self::default();
            }
        };

        match serde_json::from_str::<Vec<ScoreRecord>>(&raw) {
            Ok(records) => Self {
                records,
                corrupt_source: false,
            },
            Err(err) => {
                eprintln!(
                    "warn: corrupted score file '{}': {err}; falling back to empty history.",
                    path.display()
                );
                Self {
                    records: Vec::new(),
                    corrupt_source: true,
                }
            }
        }
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        let path = scores_file_path();
        self.save_to(&path)
    }

    pub fn save_to(&mut self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }

        // Preserve a corrupted file once before overwriting it with valid JSON.
        if self.corrupt_source && path.exists() {
            let mut backup_os = path.as_os_str().to_os_string();
            backup_os.push(".bak");
            let backup_path = PathBuf::from(backup_os);
            let _ = fs::copy(path, backup_path);
            self.corrupt_source = false;
        }

        let json = serde_json::to_string_pretty(&self.records)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);

        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
        }

        if let Err(_rename_err) = fs::rename(&tmp_path, path) {
            // On Windows, `rename` may fail if the destination already exists.
            if path.exists() {
                fs::remove_file(path)?;
            }
            fs::rename(&tmp_path, path)?;
        }

        Ok(())
    }

    pub fn add_record(&mut self, record: ScoreRecord) {
        self.records.push(record);
    }

    pub fn stats_for_mode(&self, mode_id: &str) -> ModeStats {
        let mut high = 0u32;
        let mut total = 0u64;
        let mut count = 0usize;

        for rec in &self.records {
            if rec.mode == mode_id {
                high = high.max(rec.score);
                total += rec.score as u64;
                count += 1;
            }
        }

        if count == 0 {
            ModeStats::default()
        } else {
            ModeStats {
                high_score: high,
                avg_score: total as f32 / count as f32,
                runs: count,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("lite_aim_test_{label}_{nanos}.json"))
    }

    #[test]
    fn roundtrip_and_per_mode_stats() {
        let path = unique_temp_path("roundtrip");
        let mut store = ScoreStore::default();
        store.add_record(ScoreRecord {
            mode: "gridshot".to_string(),
            score: 1000,
            hits: 10,
            shots: 12,
            accuracy: 83.3,
            timestamp: 100,
        });
        store.add_record(ScoreRecord {
            mode: "gridshot".to_string(),
            score: 2000,
            hits: 20,
            shots: 20,
            accuracy: 100.0,
            timestamp: 200,
        });
        store.add_record(ScoreRecord {
            mode: "square_micro_flick".to_string(),
            score: 500,
            hits: 5,
            shots: 8,
            accuracy: 62.5,
            timestamp: 300,
        });

        store.save_to(&path).expect("save should succeed");
        let loaded = ScoreStore::load_from(&path);

        let gs = loaded.stats_for_mode("gridshot");
        assert_eq!(gs.runs, 2);
        assert_eq!(gs.high_score, 2000);
        assert!((gs.avg_score - 1500.0).abs() < 1e-3);

        let sq = loaded.stats_for_mode("square_micro_flick");
        assert_eq!(sq.runs, 1);
        assert_eq!(sq.high_score, 500);

        let empty = loaded.stats_for_mode("freeform_micro_tracking");
        assert_eq!(empty.runs, 0);
        assert_eq!(empty.high_score, 0);
        assert_eq!(empty.avg_score, 0.0);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn corrupt_json_falls_back_safely_and_backs_up() {
        let path = unique_temp_path("corrupt");
        fs::write(&path, "{not valid json").expect("write corrupt");

        let mut store = ScoreStore::load_from(&path);
        assert_eq!(store.stats_for_mode("gridshot").runs, 0);

        store.add_record(ScoreRecord {
            mode: "gridshot".to_string(),
            score: 300,
            hits: 3,
            shots: 3,
            accuracy: 100.0,
            timestamp: 1,
        });
        store.save_to(&path).expect("save after corrupt");

        let mut backup_os = path.as_os_str().to_os_string();
        backup_os.push(".bak");
        let backup = PathBuf::from(backup_os);
        assert!(backup.exists());

        let reloaded = ScoreStore::load_from(&path);
        assert_eq!(reloaded.stats_for_mode("gridshot").high_score, 300);

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
    }
}
