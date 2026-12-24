use crate::{VideoError, VideoExportConfig, VideoFormat};
use image::codecs::gif::{GifEncoder, Repeat};
use image::codecs::png::PngEncoder;
use image::{Delay, ExtendedColorType, Frame, ImageEncoder, RgbaImage};
use std::fs::File;
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::OnceLock;

pub fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn ffmpeg_available() -> bool {
    static FFMPEG_AVAILABLE: OnceLock<bool> = OnceLock::new();
    *FFMPEG_AVAILABLE.get_or_init(|| {
        hidden_command("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

pub(crate) enum FrameSink {
    PngSequence {
        dir: PathBuf,
        frame_index: u32,
        width: u32,
        height: u32,
    },
    Gif {
        encoder: GifEncoder<BufWriter<File>>,
        delay_cs: u16,
        width: u32,
        height: u32,
    },
    Ffmpeg {
        child: Child,
        stdin: Option<BufWriter<ChildStdin>>,
    },
}

impl FrameSink {
    pub fn open(config: &VideoExportConfig, temp_audio: Option<&Path>) -> Result<Self, VideoError> {
        match config.format {
            VideoFormat::PngSequence => {
                std::fs::create_dir_all(&config.output_path)?;
                Ok(Self::PngSequence {
                    dir: config.output_path.clone(),
                    frame_index: 0,
                    width: config.width,
                    height: config.height,
                })
            }
            VideoFormat::Gif => {
                ensure_parent_dir(&config.output_path)?;
                let file = File::create(&config.output_path)?;
                let mut encoder = GifEncoder::new(BufWriter::new(file));
                encoder.set_repeat(Repeat::Infinite)?;
                let delay_cs = (100.0 / config.fps).round().clamp(1.0, 65535.0) as u16;
                Ok(Self::Gif {
                    encoder,
                    delay_cs,
                    width: config.width,
                    height: config.height,
                })
            }
            VideoFormat::Mp4 | VideoFormat::WebM => {
                ensure_parent_dir(&config.output_path)?;
                let mut cmd = hidden_command("ffmpeg");
                cmd.arg("-y")
                    .args(["-f", "rawvideo"])
                    .args(["-pix_fmt", "rgba"])
                    .args(["-s", &format!("{}x{}", config.width, config.height)])
                    .args(["-r", &format!("{:.4}", config.fps)])
                    .args(["-i", "-"]);

                if let Some(audio) = &temp_audio {
                    cmd.arg("-i").arg(audio);
                }

                // Force even pixel dimensions because yuv420p encoders reject odd widths/heights.
                cmd.args(["-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2"]);

                match config.format {
                    VideoFormat::Mp4 => {
                        cmd.args(["-c:v", "libx264"])
                            .args(["-pix_fmt", "yuv420p"])
                            .args(["-crf", &config.crf.clamp(0, 51).to_string()])
                            .args(["-preset", "medium"])
                            .args(["-movflags", "+faststart"]);
                        if temp_audio.is_some() {
                            cmd.args(["-c:a", "aac"]).args(["-b:a", "192k"]).arg("-shortest");
                        }
                    }
                    VideoFormat::WebM => {
                        cmd.args(["-c:v", "libvpx-vp9"])
                            .args(["-pix_fmt", "yuv420p"])
                            .args(["-crf", &config.crf.clamp(0, 63).to_string()])
                            .args(["-b:v", "0"]);
                        if temp_audio.is_some() {
                            cmd.args(["-c:a", "libopus"]).args(["-b:a", "160k"]).arg("-shortest");
                        }
                    }
                    VideoFormat::PngSequence | VideoFormat::Gif => {}
                }

                cmd.arg(&config.output_path)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped());

                let mut child = cmd.spawn().map_err(|e| {
                    if e.kind() == ErrorKind::NotFound {
                        VideoError::FfmpegNotFound(
                            "install ffmpeg on PATH or export as png_sequence/gif".into(),
                        )
                    } else {
                        VideoError::Io(e)
                    }
                })?;

                let stdin = child.stdin.take().ok_or_else(|| {
                    VideoError::FfmpegFailed("failed to capture ffmpeg stdin".into())
                })?;

                Ok(Self::Ffmpeg {
                    child,
                    stdin: Some(BufWriter::new(stdin)),
                })
            }
        }
    }

    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<(), VideoError> {
        match self {
            Self::PngSequence {
                dir,
                frame_index,
                width,
                height,
            } => {
                let path = dir.join(format!("frame_{:05}.png", *frame_index));
                *frame_index += 1;
                let file = File::create(path)?;
                PngEncoder::new(BufWriter::new(file)).write_image(
                    rgba,
                    *width,
                    *height,
                    ExtendedColorType::Rgba8,
                )?;
                Ok(())
            }
            Self::Gif {
                encoder,
                delay_cs,
                width,
                height,
            } => {
                let img = RgbaImage::from_raw(*width, *height, rgba.to_vec()).ok_or_else(|| {
                    VideoError::InvalidConfig("frame RGBA buffer length mismatch".into())
                })?;
                let frame = Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms((*delay_cs as u32) * 10, 1));
                encoder.encode_frame(frame)?;
                Ok(())
            }
            Self::Ffmpeg { stdin, .. } => {
                if let Some(writer) = stdin.as_mut() {
                    writer.write_all(rgba)?;
                }
                Ok(())
            }
        }
    }

    pub fn finish(self) -> Result<(), VideoError> {
        if let Self::Ffmpeg { child, mut stdin } = self {
            if let Some(mut w) = stdin.take() {
                let _ = w.flush();
                drop(w);
            }
            let output = child.wait_with_output()?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(VideoError::FfmpegFailed(stderr.trim().to_string()));
            }
        } else if let Self::Gif { encoder, .. } = self {
            drop(encoder);
        }
        Ok(())
    }
}

fn ensure_parent_dir(path: &Path) -> Result<(), VideoError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}
