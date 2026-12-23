//! FFmpeg as a separate process: decoding to raw RGB frames and encoding
//! masked frames back, with all metadata removed.
//!
//! FFmpeg is run as an external program (not linked), so veilmask stays
//! MIT/Apache-2.0 regardless of how the FFmpeg binary was built.

use image::RgbImage;
use regex::Regex;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

#[derive(Debug, thiserror::Error)]
pub enum FfmpegError {
    #[error(
        "ffmpeg was not found. Put ffmpeg next to veilmask, add it to PATH, or set VEILMASK_FFMPEG."
    )]
    NotFound,
    #[error("ffmpeg I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("could not read video information: {0}")]
    Probe(String),
    #[error("ffmpeg failed: {0}")]
    Failed(String),
}

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

/// Locate the ffmpeg binary.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("VEILMASK_FFMPEG") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let name = exe_name("ffmpeg");
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for c in [
            dir.join(&name),
            dir.join("ffmpeg").join(&name),
            dir.join("../Resources").join(&name),
        ] {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // Apps started from Finder do not get the shell's PATH.
    if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    dirs.into_iter()
        .map(|d| d.join(&name))
        .find(|p| p.is_file())
}

fn command(ffmpeg: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    /// Size of decoded frames (after rotation metadata is applied).
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_secs: f64,
    pub has_audio: bool,
}

impl VideoInfo {
    pub fn estimated_frames(&self) -> u64 {
        (self.duration_secs * self.fps).ceil().max(1.0) as u64
    }
}

/// Read stream information from `ffmpeg -i` (no ffprobe needed).
pub fn probe(ffmpeg: &Path, input: &Path) -> Result<VideoInfo, FfmpegError> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(input)
        .stdin(Stdio::null())
        .output()?;
    parse_probe(&String::from_utf8_lossy(&out.stderr))
}

pub fn parse_probe(text: &str) -> Result<VideoInfo, FfmpegError> {
    let video_re =
        Regex::new(r"Stream #\d+:\d+[^\n]*?: Video: [^\n]*?(\d{2,5})x(\d{2,5})").unwrap();
    let fps_re = Regex::new(r"Stream #\d+:\d+[^\n]*?: Video: [^\n]*?([\d.]+) (?:fps|tbr)").unwrap();
    let dur_re = Regex::new(r"Duration: (\d+):(\d+):(\d+(?:\.\d+)?)").unwrap();
    let rot_re = Regex::new(r"(?:rotation of |rotate\s*:\s*)(-?[\d.]+)").unwrap();

    let caps = video_re
        .captures(text)
        .ok_or_else(|| FfmpegError::Probe("no video stream".into()))?;
    let mut width: u32 = caps[1].parse().unwrap_or(0);
    let mut height: u32 = caps[2].parse().unwrap_or(0);
    let fps = fps_re
        .captures(text)
        .and_then(|c| c[1].parse::<f64>().ok())
        .filter(|f| *f > 0.0 && *f < 1000.0)
        .unwrap_or(30.0);
    let duration_secs = dur_re
        .captures(text)
        .map(|c| {
            c[1].parse::<f64>().unwrap_or(0.0) * 3600.0
                + c[2].parse::<f64>().unwrap_or(0.0) * 60.0
                + c[3].parse::<f64>().unwrap_or(0.0)
        })
        .unwrap_or(0.0);
    if let Some(r) = rot_re.captures(text).and_then(|c| c[1].parse::<f64>().ok()) {
        let r = (r.round() as i64).rem_euclid(360);
        if r == 90 || r == 270 {
            std::mem::swap(&mut width, &mut height);
        }
    }
    let has_audio = text.contains(": Audio:");
    if width == 0 || height == 0 {
        return Err(FfmpegError::Probe("invalid frame size".into()));
    }
    Ok(VideoInfo {
        width,
        height,
        fps,
        duration_secs,
        has_audio,
    })
}

/// Decodes a video into RGB frames at a constant frame rate.
pub struct FrameReader {
    child: Child,
    stdout: BufReader<ChildStdout>,
    width: u32,
    height: u32,
}

impl FrameReader {
    pub fn open(ffmpeg: &Path, input: &Path, info: &VideoInfo) -> Result<FrameReader, FfmpegError> {
        let mut child = command(ffmpeg)
            .args(["-hide_banner", "-v", "error", "-nostdin", "-i"])
            .arg(input)
            .args([
                "-map",
                "0:v:0",
                "-fps_mode",
                "cfr",
                "-r",
                &format!("{}", info.fps),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().expect("piped stdout");
        Ok(FrameReader {
            child,
            stdout: BufReader::with_capacity(1 << 22, stdout),
            width: info.width,
            height: info.height,
        })
    }

    /// Next frame, or `None` at the end of the video.
    pub fn next_frame(&mut self) -> Result<Option<RgbImage>, FfmpegError> {
        let len = self.width as usize * self.height as usize * 3;
        let mut buf = vec![0u8; len];
        let mut filled = 0;
        while filled < len {
            let n = self.stdout.read(&mut buf[filled..])?;
            if n == 0 {
                if filled == 0 {
                    return Ok(None);
                }
                return Err(FfmpegError::Failed("truncated frame".into()));
            }
            filled += n;
        }
        Ok(RgbImage::from_raw(self.width, self.height, buf))
    }
}

impl Drop for FrameReader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Decode the single frame shown at `seconds` (for previews in editors).
pub fn grab_frame(
    ffmpeg: &Path,
    input: &Path,
    info: &VideoInfo,
    seconds: f64,
) -> Result<RgbImage, FfmpegError> {
    let out = command(ffmpeg)
        .args([
            "-hide_banner",
            "-v",
            "error",
            "-nostdin",
            "-ss",
            &format!("{seconds:.3}"),
            "-i",
        ])
        .arg(input)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .stdin(Stdio::null())
        .output()?;
    RgbImage::from_raw(info.width, info.height, out.stdout)
        .ok_or_else(|| FfmpegError::Failed(String::from_utf8_lossy(&out.stderr).into_owned()))
}

/// Video encoder chosen from what the ffmpeg build offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderChoice {
    pub name: String,
    pub args: Vec<String>,
}

pub fn pick_encoder(ffmpeg: &Path, output: &Path) -> Result<EncoderChoice, FfmpegError> {
    let out = command(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .output()?;
    let list = String::from_utf8_lossy(&out.stdout).to_string();
    let webm = output
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("webm"));
    // Hardware encoders are listed even where the hardware or driver is
    // missing (virtual machines, some PCs); try one frame before using them.
    let candidates = encoder_candidates(&list, webm);
    for c in &candidates {
        let hardware = c.name.ends_with("_videotoolbox") || c.name.ends_with("_mf");
        if !hardware || encoder_works(ffmpeg, c) {
            return Ok(c.clone());
        }
        log::warn!("encoder {} is listed but does not work here", c.name);
    }
    Ok(candidates
        .last()
        .cloned()
        .expect("mpeg4 is always a candidate"))
}

fn encoder_works(ffmpeg: &Path, enc: &EncoderChoice) -> bool {
    command(ffmpeg)
        .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i"])
        .arg("color=c=gray:s=256x256:r=30:d=0.2")
        .args(&enc.args)
        .args(["-pix_fmt", "yuv420p", "-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn choose_encoder(encoders: &str, webm: bool) -> EncoderChoice {
    encoder_candidates(encoders, webm).remove(0)
}

/// Usable encoders in order of preference, ending with `mpeg4` (built into
/// every FFmpeg).
fn encoder_candidates(encoders: &str, webm: bool) -> Vec<EncoderChoice> {
    let mut out = Vec::new();
    let has = |n: &str| {
        encoders
            .lines()
            .any(|l| l.split_whitespace().nth(1) == Some(n))
    };
    let e = |name: &str, args: &[&str]| EncoderChoice {
        name: name.to_string(),
        args: args.iter().map(|s| s.to_string()).collect(),
    };
    if webm {
        if has("libvpx-vp9") {
            out.push(e(
                "libvpx-vp9",
                &[
                    "-c:v",
                    "libvpx-vp9",
                    "-crf",
                    "30",
                    "-b:v",
                    "0",
                    "-row-mt",
                    "1",
                ],
            ));
        }
        if has("libaom-av1") {
            out.push(e(
                "libaom-av1",
                &["-c:v", "libaom-av1", "-crf", "30", "-cpu-used", "6"],
            ));
        }
    }
    let candidates: [(&str, &[&str]); 6] = [
        (
            "libx264",
            &["-c:v", "libx264", "-preset", "medium", "-crf", "18"],
        ),
        ("libopenh264", &["-c:v", "libopenh264", "-b:v", "8M"]),
        (
            "h264_videotoolbox",
            &["-c:v", "h264_videotoolbox", "-b:v", "8M"],
        ),
        ("h264_mf", &["-c:v", "h264_mf", "-b:v", "8M"]),
        (
            "libsvtav1",
            &["-c:v", "libsvtav1", "-crf", "30", "-preset", "8"],
        ),
        ("mpeg4", &["-c:v", "mpeg4", "-q:v", "2"]),
    ];
    for (name, args) in candidates {
        if has(name) && name != "mpeg4" {
            out.push(e(name, args));
        }
    }
    out.push(e("mpeg4", &["-c:v", "mpeg4", "-q:v", "2"]));
    out
}

#[derive(Debug, Clone)]
pub struct WriterOptions {
    pub keep_audio: bool,
}

/// Encodes RGB frames into a new file. Global, stream and chapter metadata
/// (GPS, device, creation time, ...) and every data/subtitle/attachment
/// stream are dropped: only one video stream and optional audio are kept.
pub struct FrameWriter {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr_path: PathBuf,
}

impl FrameWriter {
    pub fn create(
        ffmpeg: &Path,
        source: &Path,
        output: &Path,
        info: &VideoInfo,
        encoder: &EncoderChoice,
        opt: &WriterOptions,
    ) -> Result<FrameWriter, FfmpegError> {
        let mut c = command(ffmpeg);
        c.args(["-hide_banner", "-v", "error", "-y"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24"])
            .args(["-s", &format!("{}x{}", info.width, info.height)])
            .args(["-r", &format!("{}", info.fps)])
            .args(["-i", "-"]);
        let audio = opt.keep_audio && info.has_audio;
        if audio {
            c.arg("-i").arg(source);
        }
        c.args(["-map", "0:v:0"]);
        if audio {
            c.args(["-map", "1:a?", "-c:a", "aac", "-b:a", "192k"]);
        }
        c.args(&encoder.args)
            .args([
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-pix_fmt",
                "yuv420p",
            ])
            .args(["-map_metadata", "-1", "-map_chapters", "-1"])
            .args([
                "-fflags",
                "+bitexact",
                "-flags:v",
                "+bitexact",
                "-flags:a",
                "+bitexact",
            ])
            .args(["-sn", "-dn"]);
        let is_mp4 = output
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["mp4", "mov", "m4v"].contains(&e.to_ascii_lowercase().as_str()));
        if is_mp4 {
            c.args(["-movflags", "+faststart"]);
        }
        c.arg(output);
        let stderr_path = std::env::temp_dir().join(format!(
            "veilmask-ffmpeg-{}-{}.log",
            std::process::id(),
            output.file_name().and_then(|s| s.to_str()).unwrap_or("out")
        ));
        let stderr = std::fs::File::create(&stderr_path)?;
        let mut child = c
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr))
            .spawn()?;
        let stdin = child.stdin.take();
        Ok(FrameWriter {
            child,
            stdin,
            stderr_path,
        })
    }

    pub fn write(&mut self, frame: &RgbImage) -> Result<(), FfmpegError> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| FfmpegError::Failed("encoder closed".into()))?;
        stdin.write_all(frame.as_raw()).map_err(|e| {
            let log = std::fs::read_to_string(&self.stderr_path).unwrap_or_default();
            FfmpegError::Failed(format!("{e}: {log}"))
        })
    }

    pub fn finish(mut self) -> Result<(), FfmpegError> {
        drop(self.stdin.take());
        let status = self.child.wait()?;
        let log = std::fs::read_to_string(&self.stderr_path).unwrap_or_default();
        let _ = std::fs::remove_file(&self.stderr_path);
        if status.success() {
            Ok(())
        } else {
            Err(FfmpegError::Failed(log))
        }
    }
}

impl Drop for FrameWriter {
    fn drop(&mut self) {
        if self.stdin.is_some() {
            drop(self.stdin.take());
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ffmpeg_info() {
        let text = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'a.mp4':\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 1000 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 30 fps, 30 tbr, 15360 tbn (default)\n  Stream #0:1[0x2](und): Audio: aac (LC), 48000 Hz, stereo\n";
        let i = parse_probe(text).unwrap();
        assert_eq!((i.width, i.height), (1920, 1080));
        assert_eq!(i.fps, 30.0);
        assert!((i.duration_secs - 62.5).abs() < 1e-6);
        assert!(i.has_audio);
    }

    #[test]
    fn rotated_phone_video() {
        let text = "  Duration: 00:00:05.00\n  Stream #0:0: Video: hevc, yuv420p, 1920x1080, 29.97 fps\n      Side data:\n        displaymatrix: rotation of -90.00 degrees\n";
        let i = parse_probe(text).unwrap();
        assert_eq!((i.width, i.height), (1080, 1920));
        assert!(!i.has_audio);
    }

    #[test]
    fn encoder_preference() {
        let list =
            " V....D libopenh264          OpenH264\n V.S... mpeg4                MPEG-4 part 2\n";
        assert_eq!(choose_encoder(list, false).name, "libopenh264");
        assert_eq!(choose_encoder("", false).name, "mpeg4");
    }
}
