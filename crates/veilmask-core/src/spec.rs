//! Machine capability check, used to switch heavy features on or off.

use serde::Serialize;
use sysinfo::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Tier {
    /// Image and text only; video analysis is slow, live mode is off.
    Low,
    /// Offline video with incremental OCR; live mode at reduced rate.
    Standard,
    /// Offline video with OCR on every changed frame; live mode enabled.
    High,
}

#[derive(Debug, Clone, Serialize)]
pub struct Capabilities {
    pub logical_cores: usize,
    pub total_memory_gb: f64,
    pub tier: Tier,
    /// Live (screen-share) masking can be started.
    pub live_mode: bool,
    /// Target frames per second for live mode.
    pub live_fps: u32,
    /// Longest side, in pixels, that frames are scaled to before OCR.
    pub analysis_max_side: u32,
    /// OCR worker threads for offline video.
    pub ocr_threads: usize,
}

impl Capabilities {
    pub fn detect() -> Capabilities {
        let mem_bytes = match System::new() {
            Ok(mut sys) => {
                sys.refresh_memory();
                sys.total_memory()
            }
            Err(_) => 0,
        };
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let mem_gb = mem_bytes as f64 / 1024.0 / 1024.0 / 1024.0;
        Capabilities::from_numbers(cores, mem_gb)
    }

    pub fn from_numbers(cores: usize, mem_gb: f64) -> Capabilities {
        let tier = if cores >= 8 && mem_gb >= 12.0 {
            Tier::High
        } else if cores >= 4 && mem_gb >= 6.0 {
            Tier::Standard
        } else {
            Tier::Low
        };
        let (live_mode, live_fps, analysis_max_side) = match tier {
            Tier::High => (true, 10, 2560),
            Tier::Standard => (true, 4, 1920),
            Tier::Low => (false, 0, 1600),
        };
        Capabilities {
            logical_cores: cores,
            total_memory_gb: (mem_gb * 10.0).round() / 10.0,
            tier,
            live_mode,
            live_fps,
            analysis_max_side,
            ocr_threads: (cores / 2).clamp(1, 8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers() {
        assert_eq!(Capabilities::from_numbers(2, 4.0).tier, Tier::Low);
        assert!(!Capabilities::from_numbers(2, 4.0).live_mode);
        assert_eq!(Capabilities::from_numbers(4, 8.0).tier, Tier::Standard);
        assert_eq!(Capabilities::from_numbers(16, 32.0).tier, Tier::High);
    }
}
