use std::{path::Path, ptr, sync::OnceLock};

use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFAttributes, IMFMediaType, IMFSample, IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
            MF_MT_VIDEO_ROTATION, MF_PD_DURATION, MF_SOURCE_READER_ALL_STREAMS,
            MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
            MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
            MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFAudioFormat_Float,
            MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Audio, MFMediaType_Video,
            MFSTARTUP_FULL, MFStartup, MFVideoFormat_RGB32,
        },
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::{GUID, HSTRING},
};

use super::{
    picture,
    prepare::{Prepared, Unit},
    resample::{MODEL_RATE, Resampler},
};

const FRAME_EVERY: f64 = 10.0;
const MAX_FRAMES: usize = 120;
const MOST_SKIPPED: usize = 600;

const SHOT_STEP: f64 = 3.0;
const MOST_LOOKED_AT: usize = 300;
const SAME_SHOT_BITS: u32 = 4;
/// Closer than this, read on instead of seeking: decoding 4 s is cheaper than a seek back to a keyframe.
const READ_ON_SECONDS: f64 = 4.0;

const HUNDRED_NANOSECONDS: f64 = 10_000_000.0;

pub(super) fn identity() -> String {
    format!(
        "a frame per shot: looks every {SHOT_STEP} s (at most {MOST_LOOKED_AT}), 8x8 average hash, more than {SAME_SHOT_BITS} bits apart; past {MAX_FRAMES} shots, {MAX_FRAMES} spread over the whole video; stops at the end of the video stream"
    )
}

pub(super) const LEGACY_IDENTITY: &str =
    "a frame per shot: looks every 3 s (at most 300), 8x8 average hash, more than 4 bits apart; the first 120 shots";

pub fn frames(path: &Path, emit: &mut dyn FnMut(Unit) -> bool) -> Result<(), String> {
    with_com(|| read(path, Plan::Shots, emit))
}

pub fn frames_at(path: &Path, fractions: &[f64], emit: &mut dyn FnMut(Unit) -> bool) -> Result<(), String> {
    let times = |duration: f64| {
        if duration > 0.0 {
            fractions.iter().map(|fraction| fraction * duration).collect()
        } else {
            vec![0.0]
        }
    };
    with_com(|| read(path, Plan::At(&times), emit))
}

enum Plan<'a> {
    /// Frames at these moments (the quick first pass and search examples).
    At(&'a dyn Fn(f64) -> Vec<f64>),
    /// One frame per shot (`SHOT_STEP`).
    Shots,
}

fn with_com(read: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = read();
        if com.is_ok() {
            CoUninitialize();
        }
        result
    }
}

fn startup() -> Result<(), String> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED
        .get_or_init(|| {
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(|e| format!("Media Foundation won't start: {e}"))
        })
        .clone()
}

fn read(path: &Path, plan: Plan, emit: &mut dyn FnMut(Unit) -> bool) -> Result<(), String> {
    startup()?;
    unsafe {
        let mut attributes: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attributes, 1).map_err(|e| e.to_string())?;
        let attributes = attributes.ok_or("no attributes")?;
        attributes
            .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
            .map_err(|e| e.to_string())?;

        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attributes).map_err(|e| {
            format!("Windows can't open this video (it plays MP4, MOV and AVI of the usual kinds): {e}")
        })?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        reader
            .SetStreamSelection(stream, true)
            .map_err(|_| "there is no video in it".to_owned())?;

        let wanted = MFCreateMediaType().map_err(|e| e.to_string())?;
        wanted
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| e.to_string())?;
        wanted
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| e.to_string())?;
        reader
            .SetCurrentMediaType(stream, None, &wanted)
            .map_err(|e| format!("Windows has no decoder for this video: {e}"))?;

        let rotation = reader
            .GetNativeMediaType(stream, 0)
            .ok()
            .map_or(0, |native| rotation_of(&native));
        let duration = duration_of(&reader);

        let (times, shots) = match plan {
            Plan::At(times) => {
                let mut times = times(duration);
                times.sort_by(f64::total_cmp);
                (times, false)
            }
            Plan::Shots if duration > MAX_FRAMES as f64 * SHOT_STEP => {
                let shots = shots_in(&reader, stream, duration)?;
                (spread(&shots, MAX_FRAMES), false)
            }
            Plan::Shots => (shot_times(duration), true),
        };
        let mut sent = 0;
        let mut at: Option<f64> = None;
        let mut kept: Option<u64> = None;
        let mut last_shown: Option<i64> = None;
        for seconds in times {
            let (frame, shown) = match frame_from(&reader, stream, seconds, &mut at)? {
                Sample::Frame(frame, shown) => (frame, shown),
                Sample::Missed => continue,
                Sample::Ended => break,
            };
            // SeekGrain: the locator is the time of the frame actually decoded, not the time asked for
            // (a stream that starts late, or a seek that lands on a keyframe, shows another moment).
            if last_shown == Some(shown) {
                continue;
            }
            last_shown = Some(shown);
            if shots {
                let hash = average_hash(&frame);
                if kept.is_some_and(|kept| (kept ^ hash).count_ones() <= SAME_SHOT_BITS) {
                    continue;
                }
                kept = Some(hash);
                if sent == MAX_FRAMES {
                    break;
                }
            }
            let (rgb, width, height) = upright(frame, rotation);
            let bitmap = picture::from_rgb(&rgb, width, height)?;
            sent += 1;
            let locator = (shown.max(0) as f64 / HUNDRED_NANOSECONDS * 1000.0).round() as u64;
            if !emit(Unit {
                locator,
                input: Prepared::Image(bitmap),
            }) {
                return Ok(());
            }
        }
        if sent == 0 {
            return Err("no frames could be read from it".into());
        }
        Ok(())
    }
}

unsafe fn shots_in(reader: &IMFSourceReader, stream: u32, duration: f64) -> Result<Vec<f64>, String> {
    let mut at: Option<f64> = None;
    let mut kept: Option<u64> = None;
    let mut last_shown: Option<i64> = None;
    let mut shots = Vec::new();
    for seconds in shot_times(duration) {
        let (frame, shown) = match unsafe { frame_from(reader, stream, seconds, &mut at)? } {
            Sample::Frame(frame, shown) => (frame, shown),
            Sample::Missed => continue,
            Sample::Ended => break,
        };
        if last_shown == Some(shown) {
            continue;
        }
        last_shown = Some(shown);
        let hash = average_hash(&frame);
        if kept.is_some_and(|kept| (kept ^ hash).count_ones() <= SAME_SHOT_BITS) {
            continue;
        }
        kept = Some(hash);
        shots.push(shown.max(0) as f64 / HUNDRED_NANOSECONDS);
    }
    Ok(shots)
}

/// At most `most` of `times`, evenly spread from the first to the last.
fn spread(times: &[f64], most: usize) -> Vec<f64> {
    if times.len() <= most || most < 2 {
        return times.iter().copied().take(most).collect();
    }
    (0..most)
        .map(|n| times[(n * (times.len() - 1) + (most - 1) / 2) / (most - 1)])
        .collect()
}

pub fn sound(path: &Path, from: f64, seconds: Option<f64>, each: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String> {
    with_com(|| read_sound(path, from, seconds, each))
}

pub fn sound_length(path: &Path) -> Option<f64> {
    let mut seconds = None;
    let _ = with_com(|| {
        startup()?;
        let duration = unsafe {
            duration_of(
                &MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None::<&IMFAttributes>)
                    .map_err(|e| e.to_string())?,
            )
        };
        seconds = (duration > 0.0).then_some(duration);
        Ok(())
    });
    seconds
}

fn read_sound(
    path: &Path,
    from: f64,
    seconds: Option<f64>,
    each: &mut dyn FnMut(&[f32]) -> bool,
) -> Result<(), String> {
    startup()?;
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None::<&IMFAttributes>)
            .map_err(|e| format!("Windows can't open it: {e}"))?;
        let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
        reader
            .SetStreamSelection(stream, true)
            .map_err(|_| "there is no sound in it".to_owned())?;
        let wanted = MFCreateMediaType().map_err(|e| e.to_string())?;
        wanted
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| e.to_string())?;
        wanted
            .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)
            .map_err(|e| e.to_string())?;
        reader
            .SetCurrentMediaType(stream, None, &wanted)
            .map_err(|e| format!("Windows has no decoder for its sound: {e}"))?;
        let shape = |reader: &IMFSourceReader| -> Result<(usize, u32), String> {
            let current = reader.GetCurrentMediaType(stream).map_err(|e| e.to_string())?;
            let channels = current
                .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
                .map_err(|e| e.to_string())?
                .max(1) as usize;
            let rate = current
                .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                .map_err(|e| e.to_string())?;
            Ok((channels, rate))
        };
        let (mut channels, mut rate) = shape(&reader)?;
        let start = (from.max(0.0) * HUNDRED_NANOSECONDS) as i64;
        if start > 0 {
            let position = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from(start);
            reader
                .SetCurrentPosition(&GUID::zeroed(), &position)
                .map_err(|e| format!("can't move through its sound: {e}"))?;
        }
        let mut left = seconds.map(|seconds| (seconds * f64::from(MODEL_RATE)) as usize);
        let mut resampler: Option<Resampler> = None;
        let (mut mono, mut out) = (Vec::new(), Vec::new());
        loop {
            let (mut flags, mut timestamp) = (0u32, 0i64);
            let mut sample: Option<IMFSample> = None;
            reader
                .ReadSample(
                    stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
                .map_err(|e| format!("can't read its sound: {e}"))?;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                (channels, rate) = shape(&reader)?;
                resampler = None;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            let Some(sample) = sample else { continue };
            let buffer = sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
            let (mut data, mut length) = (ptr::null_mut(), 0u32);
            buffer
                .Lock(&mut data, None, Some(&mut length))
                .map_err(|e| e.to_string())?;
            mono.clear();
            if !data.is_null() {
                let bytes = std::slice::from_raw_parts(data, length as usize);
                let early = if timestamp < start {
                    ((start - timestamp) as f64 / HUNDRED_NANOSECONDS * f64::from(rate)) as usize
                } else {
                    0
                };
                mono.extend(bytes.chunks_exact(4 * channels).skip(early).map(|frame| {
                    frame
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]))
                        .sum::<f32>()
                        / channels as f32
                }));
            }
            let _ = buffer.Unlock();
            out.clear();
            if rate == MODEL_RATE {
                out.extend_from_slice(&mono);
            } else {
                let resampler = match &mut resampler {
                    Some(resampler) => resampler,
                    none => none.insert(Resampler::new(rate, MODEL_RATE)?),
                };
                resampler.push(&mono, &mut out);
            }
            if let Some(left) = left.as_mut() {
                out.truncate(*left);
                *left -= out.len();
            }
            let more = out.is_empty() || each(&out);
            if !more || left == Some(0) {
                return Ok(());
            }
        }
        out.clear();
        if let Some(resampler) = resampler.as_mut() {
            resampler.finish(&mut out);
        }
        if let Some(left) = left {
            out.truncate(left);
        }
        if !out.is_empty() {
            each(&out);
        }
        Ok(())
    }
}

/// Moments to look at for `Plan::Shots`: every `SHOT_STEP` seconds from 0.5 s, at most `MOST_LOOKED_AT`.
fn shot_times(duration: f64) -> Vec<f64> {
    if duration <= 0.0 || !duration.is_finite() {
        return vec![0.0];
    }
    let step = SHOT_STEP.max(duration / MOST_LOOKED_AT as f64);
    let first = 0.5f64.min(duration / 2.0);
    (0..MOST_LOOKED_AT)
        .map(|n| first + n as f64 * step)
        .take_while(|&t| t < duration)
        .collect()
}

/// DigUp's `averageHash`: 64 bits, one per cell of an 8x8 grid, set where the cell is brighter than the
/// mean. Cells are averaged over a sparse grid of pixels, which is enough to tell shots apart.
fn average_hash(frame: &Frame) -> u64 {
    const SIDE: usize = 8;
    const PER_CELL: usize = 6;
    if frame.width == 0 || frame.height == 0 {
        return 0;
    }
    let row_bytes = frame.stride.unsigned_abs();
    let mut cells = [0u32; SIDE * SIDE];
    for (cell, value) in cells.iter_mut().enumerate() {
        let (cx, cy) = (cell % SIDE, cell / SIDE);
        let mut sum = 0u32;
        for sy in 0..PER_CELL {
            for sx in 0..PER_CELL {
                let x = ((cx * PER_CELL + sx) * 2 + 1) * frame.width / (SIDE * PER_CELL * 2);
                let y = ((cy * PER_CELL + sy) * 2 + 1) * frame.height / (SIDE * PER_CELL * 2);
                let row = if frame.stride < 0 { frame.height - 1 - y } else { y };
                let at = row * row_bytes + x * 4;
                let (b, g, r) = (frame.bgra[at] as u32, frame.bgra[at + 1] as u32, frame.bgra[at + 2] as u32);
                sum += (r * 299 + g * 587 + b * 114) / 1000;
            }
        }
        *value = sum / (PER_CELL * PER_CELL) as u32;
    }
    let mean = cells.iter().sum::<u32>() / (SIDE * SIDE) as u32;
    cells
        .iter()
        .enumerate()
        .filter(|(_, value)| **value > mean)
        .fold(0u64, |hash, (index, _)| hash | 1 << index)
}

#[allow(dead_code)]
fn frame_times(duration: f64) -> Vec<f64> {
    if duration <= 0.0 {
        return vec![0.0];
    }
    let every = FRAME_EVERY.max(duration / MAX_FRAMES as f64);
    let times: Vec<f64> = (0..MAX_FRAMES)
        .map(|n| (n as f64 + 0.5) * every)
        .take_while(|&t| t < duration)
        .collect();
    if times.is_empty() { vec![duration / 2.0] } else { times }
}

unsafe fn duration_of(reader: &IMFSourceReader) -> f64 {
    unsafe {
        reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|value| u64::try_from(&value).ok())
            .map_or(0.0, |hundred_ns| hundred_ns as f64 / HUNDRED_NANOSECONDS)
    }
}

unsafe fn rotation_of(media_type: &IMFMediaType) -> u32 {
    unsafe {
        media_type
            .GetUINT32(&MF_MT_VIDEO_ROTATION)
            .map_or(0, |degrees| degrees % 360)
    }
}

struct Frame {
    bgra: Vec<u8>,
    width: usize,
    height: usize,
    stride: isize,
}

enum Sample {
    /// A frame, with the time it is shown at (100 ns units).
    Frame(Frame, i64),
    /// None within MOST_SKIPPED frames.
    Missed,
    /// The video stream ended before `seconds`.
    Ended,
}

/// The first frame at or after `seconds`. `at` is where the reader is: a moment a little ahead is read on
/// to; anything else is a seek.
unsafe fn frame_from(reader: &IMFSourceReader, stream: u32, seconds: f64, at: &mut Option<f64>) -> Result<Sample, String> {
    unsafe {
        let read_on = at.is_some_and(|at| seconds >= at && seconds - at <= READ_ON_SECONDS);
        if !read_on {
            let position = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from(
                (seconds * HUNDRED_NANOSECONDS) as i64,
            );
            reader
                .SetCurrentPosition(&GUID::zeroed(), &position)
                .map_err(|e| format!("can't move through the video: {e}"))?;
        }

        let target = (seconds * HUNDRED_NANOSECONDS) as i64;
        for _ in 0..MOST_SKIPPED {
            let (mut flags, mut timestamp) = (0u32, 0i64);
            let mut sample: Option<IMFSample> = None;
            reader
                .ReadSample(
                    stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
                .map_err(|e| format!("can't read the video: {e}"))?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                *at = None;
                return Ok(Sample::Ended);
            }
            let Some(sample) = sample else { continue };
            *at = Some(timestamp as f64 / HUNDRED_NANOSECONDS);
            if timestamp < target {
                continue;
            }
            return copy_frame(reader, stream, &sample).map(|frame| Sample::Frame(frame, timestamp));
        }
        *at = None;
        Ok(Sample::Missed)
    }
}

unsafe fn copy_frame(reader: &IMFSourceReader, stream: u32, sample: &IMFSample) -> Result<Frame, String> {
    unsafe {
        let current = reader.GetCurrentMediaType(stream).map_err(|e| e.to_string())?;
        let size = current.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| e.to_string())?;
        let (width, height) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize);
        let stride = current
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map_or((width * 4) as isize, |s| s as i32 as isize);

        let buffer = sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
        let (mut data, mut length) = (ptr::null_mut(), 0u32);
        buffer
            .Lock(&mut data, None, Some(&mut length))
            .map_err(|e| e.to_string())?;
        let needed = stride.unsigned_abs() * height;
        let bgra = if data.is_null() || (length as usize) < needed {
            None
        } else {
            Some(std::slice::from_raw_parts(data, needed).to_vec())
        };
        let _ = buffer.Unlock();
        let bgra = bgra.ok_or("the frame is smaller than it says")?;
        Ok(Frame {
            bgra,
            width,
            height,
            stride,
        })
    }
}

fn upright(frame: Frame, rotation: u32) -> (Vec<u8>, u32, u32) {
    let Frame {
        bgra,
        width,
        height,
        stride,
    } = frame;
    let row_bytes = stride.unsigned_abs();
    let pixel = |x: usize, y: usize| {
        let row = if stride < 0 { height - 1 - y } else { y };
        let at = row * row_bytes + x * 4;
        [bgra[at + 2], bgra[at + 1], bgra[at]]
    };
    let (out_width, out_height) = if rotation == 90 || rotation == 270 {
        (height, width)
    } else {
        (width, height)
    };
    let mut rgb = Vec::with_capacity(out_width * out_height * 3);
    for y in 0..out_height {
        for x in 0..out_width {
            let (source_x, source_y) = match rotation {
                90 => (y, height - 1 - x),
                180 => (width - 1 - x, height - 1 - y),
                270 => (width - 1 - y, x),
                _ => (x, y),
            };
            rgb.extend_from_slice(&pixel(source_x, source_y));
        }
    }
    (rgb, out_width as u32, out_height as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shots_are_looked_at_every_three_seconds() {
        assert_eq!(shot_times(10.0), [0.5, 3.5, 6.5, 9.5]);
        assert_eq!(shot_times(0.6), [0.3]);
        assert_eq!(shot_times(0.0), [0.0]);
        let long = shot_times(3600.0);
        assert_eq!(long.len(), MOST_LOOKED_AT);
        assert!((long[1] - long[0] - 12.0).abs() < 1e-9);
    }

    fn flat(width: usize, height: usize, shade: impl Fn(usize, usize) -> u8) -> Frame {
        let mut bgra = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let v = shade(x, y);
                bgra.extend_from_slice(&[v, v, v, 0]);
            }
        }
        Frame {
            bgra,
            width,
            height,
            stride: (width * 4) as isize,
        }
    }

    #[test]
    #[ignore]
    fn video_read_time() {
        let paths = std::env::var("TEST_VIDEOS").expect("TEST_VIDEOS");
        for path in paths.split(';').filter(|p| !p.is_empty()) {
            let path = std::path::Path::new(path);
            for (name, every_10_s) in [("shots", false), ("every 10 s", true)] {
                let started = std::time::Instant::now();
                let mut locators = Vec::new();
                let mut emit = |unit: Unit| {
                    locators.push(unit.locator);
                    true
                };
                let result = if every_10_s {
                    with_com(|| read(path, Plan::At(&frame_times), &mut emit))
                } else {
                    frames(path, &mut emit)
                };
                println!(
                    "{} | {name} | {:?} | {} frames | {} ms | locators {:?}",
                    path.display(),
                    result.err(),
                    locators.len(),
                    started.elapsed().as_millis(),
                    &locators[..locators.len().min(40)]
                );
                if !every_10_s {
                    // Reading only the frames the shot plan picked: for a long video this is the second pass
                    // alone, so the shot scan costs the difference.
                    let picked: Vec<f64> = locators.iter().map(|&ms| ms as f64 / 1000.0).collect();
                    let started = std::time::Instant::now();
                    let mut count = 0;
                    let result = with_com(|| {
                        read(path, Plan::At(&|_| picked.clone()), &mut |_| {
                            count += 1;
                            true
                        })
                    });
                    println!(
                        "{} | the picked frames only | {:?} | {count} frames | {} ms",
                        path.display(),
                        result.err(),
                        started.elapsed().as_millis()
                    );
                }
            }
        }
    }

    #[test]
    fn a_long_video_s_shots_are_spread_over_all_of_it() {
        let shots: Vec<f64> = (0..300).map(|n| n as f64 * 3.0).collect();
        let picked = spread(&shots, MAX_FRAMES);
        assert_eq!(picked.len(), MAX_FRAMES);
        assert_eq!(picked[0], 0.0);
        assert_eq!(*picked.last().unwrap(), 897.0);
        assert!(picked.windows(2).all(|w| w[0] < w[1]));
        let late = picked.iter().filter(|&&t| t >= 450.0).count();
        assert!((59..=61).contains(&late), "{late}");
        assert_eq!(spread(&shots[..10], MAX_FRAMES), shots[..10].to_vec());
    }

    #[test]
    fn average_hash_tells_shots_apart() {
        let left_bright = flat(320, 180, |x, _| if x < 160 { 230 } else { 20 });
        let top_bright = flat(320, 180, |_, y| if y < 90 { 230 } else { 20 });
        let slightly_changed = flat(320, 180, |x, y| if x < 160 { 225 } else { 20 + (y % 3) as u8 });
        let (a, b, c) = (average_hash(&left_bright), average_hash(&top_bright), average_hash(&slightly_changed));
        assert!((a ^ b).count_ones() > SAME_SHOT_BITS);
        assert!((a ^ c).count_ones() <= SAME_SHOT_BITS);
        // Upside-down storage (negative stride) reads the same picture.
        let mut flipped = flat(320, 180, |x, y| if x < 160 { 230 } else { 20 + (y == 0) as u8 });
        flipped.stride = -flipped.stride;
        assert!((average_hash(&flipped) ^ a).count_ones() <= SAME_SHOT_BITS);
    }

    #[test]
    fn frames_every_ten_seconds() {
        assert_eq!(frame_times(35.0), [5.0, 15.0, 25.0]);
        assert_eq!(frame_times(22.0), [5.0, 15.0]);
        assert_eq!(frame_times(12.0), [5.0]);
        assert_eq!(frame_times(5.0), [2.5]);
    }

    fn frame(stride: isize) -> Frame {
        let rows = [[[255, 0, 0, 0], [0, 255, 0, 0]], [[0, 0, 255, 0], [255, 255, 255, 0]]];
        let mut bgra = Vec::new();
        let order: Vec<usize> = if stride < 0 { vec![1, 0] } else { vec![0, 1] };
        for row in order {
            rows[row].iter().for_each(|px| bgra.extend_from_slice(px));
        }
        Frame {
            bgra,
            width: 2,
            height: 2,
            stride,
        }
    }

    const BLUE: [u8; 3] = [0, 0, 255];
    const GREEN: [u8; 3] = [0, 255, 0];
    const RED: [u8; 3] = [255, 0, 0];
    const WHITE: [u8; 3] = [255, 255, 255];

    fn pixels(rgb: &[u8]) -> Vec<[u8; 3]> {
        rgb.as_chunks::<3>().0.iter().map(|p| [p[0], p[1], p[2]]).collect()
    }

    #[test]
    fn rotation_is_clockwise() {
        let (rgb, width, height) = upright(frame(8), 90);
        assert_eq!((width, height), (2, 2));
        assert_eq!(pixels(&rgb), [RED, BLUE, WHITE, GREEN]);
        assert_eq!(pixels(&upright(frame(8), 180).0), [WHITE, RED, GREEN, BLUE]);
        assert_eq!(pixels(&upright(frame(8), 270).0), [GREEN, WHITE, BLUE, RED]);
    }
}
