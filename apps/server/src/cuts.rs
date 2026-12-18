//! Where a video can be cut into segments without re-encoding it: at keyframes.
//!
//! A Matroska file lists its keyframes in an index (the Cues), read here in a few
//! small reads. Any other file is walked through once by ffprobe, which takes as long
//! as reading it; either way the answer is kept with the video.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use tokio::process::Command;

/// Segments are at least this long, in seconds, and end at the next keyframe.
const SEGMENT: f64 = 6.0;

/// The start of each segment, in seconds; the first is the start of the film.
pub async fn of(path: &Path) -> anyhow::Result<Vec<f64>> {
    let file = path.to_owned();
    let indexed = tokio::task::spawn_blocking(move || matroska_keyframes(&file).ok().flatten()).await?;
    let keyframes = match indexed {
        Some(keyframes) => keyframes,
        None => walked_keyframes(path).await?,
    };
    Ok(plan(keyframes))
}

/// A segment may only start at a keyframe with no other right after it: ffmpeg is sent to
/// such a keyframe by a time a little past it, and must not find the next one instead.
const ALONE: f64 = 0.25;

fn plan(mut keyframes: Vec<f64>) -> Vec<f64> {
    keyframes.sort_by(f64::total_cmp);
    let mut cuts = vec![0.0];
    for (n, at) in keyframes.iter().enumerate() {
        let alone = keyframes.get(n + 1).is_none_or(|next| next - at >= ALONE);
        if alone && *at >= cuts[cuts.len() - 1] + SEGMENT {
            cuts.push(*at);
        }
    }
    cuts
}

/// Every keyframe of the picture, from the packets themselves.
async fn walked_keyframes(path: &Path) -> anyhow::Result<Vec<f64>> {
    let out = Command::new("nice")
        .args(["-n", "19", "ffprobe", "-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "packet=pts_time,flags", "-of", "csv=p=0"])
        .arg(path)
        .kill_on_drop(true)
        .output()
        .await?;
    anyhow::ensure!(
        out.status.success(),
        "ffprobe: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let listed = String::from_utf8_lossy(&out.stdout);
    Ok(listed
        .lines()
        .filter_map(|line| {
            let (at, flags) = line.split_once(',')?;
            flags.starts_with('K').then(|| at.parse().ok())?
        })
        .collect())
}

const EBML: u64 = 0x1A45_DFA3;
const SEGMENT_ELEMENT: u64 = 0x1853_8067;
const SEEK_HEAD: u64 = 0x114D_9B74;
const SEEK: u64 = 0x4DBB;
const SEEK_ID: u64 = 0x53AB;
const SEEK_POSITION: u64 = 0x53AC;
const INFO: u64 = 0x1549_A966;
const TIMESTAMP_SCALE: u64 = 0x2A_D7B1;
const TRACKS: u64 = 0x1654_AE6B;
const TRACK_ENTRY: u64 = 0xAE;
const TRACK_NUMBER: u64 = 0xD7;
const TRACK_TYPE: u64 = 0x83;
const CUES: u64 = 0x1C53_BB6B;
const CUE_POINT: u64 = 0xBB;
const CUE_TIME: u64 = 0xB3;
const CUE_TRACK_POSITIONS: u64 = 0xB7;
const CUE_TRACK: u64 = 0xF7;
const CLUSTER: u64 = 0x1F43_B675;

/// The index never comes near this; a file that claims more is not trusted.
const LARGEST_INDEX: u64 = 64 << 20;

/// A variable-length number: `(value, bytes used)`. An id keeps its length marker, a size does not.
fn number(buf: &[u8], id: bool) -> Option<(u64, usize)> {
    let first = *buf.first()?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || buf.len() < len {
        return None;
    }
    let start = if id {
        u64::from(first)
    } else {
        u64::from(first) & (0xFF >> len)
    };
    Some((buf[1..len].iter().fold(start, |n, byte| n << 8 | u64::from(*byte)), len))
}

/// The elements directly inside `buf`, as `(id, content)`. Stops at whatever is cut short.
fn elements(mut buf: &[u8]) -> Vec<(u64, &[u8])> {
    let mut found = Vec::new();
    while let Some((id, a)) = number(buf, true) {
        let Some((size, b)) = number(&buf[a..], false) else {
            break;
        };
        let Some(content) = usize::try_from(size).ok().and_then(|size| buf.get(a + b..a + b + size)) else {
            break;
        };
        found.push((id, content));
        buf = &buf[a + b + content.len()..];
    }
    found
}

fn unsigned(content: &[u8]) -> u64 {
    content.iter().fold(0, |n, byte| n << 8 | u64::from(*byte))
}

fn child(content: &[u8], id: u64) -> Option<u64> {
    elements(content)
        .into_iter()
        .find(|(found, _)| *found == id)
        .map(|(_, value)| unsigned(value))
}

/// The id and size of the element at the reader's position, which is left at its content.
fn header(file: &mut File) -> io::Result<Option<(u64, u64)>> {
    let mut buf = [0; 12];
    let at = file.stream_position()?;
    let read = file.read(&mut buf)?;
    let Some((id, a)) = number(&buf[..read], true) else {
        return Ok(None);
    };
    let Some((size, b)) = number(&buf[a..read], false) else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(at + (a + b) as u64))?;
    Ok(Some((id, size)))
}

fn content(file: &mut File, size: u64) -> io::Result<Vec<u8>> {
    if size > LARGEST_INDEX {
        return Err(io::Error::other("an index this large is not an index"));
    }
    let mut buf = vec![0; size as usize];
    file.read_exact(&mut buf)?;
    Ok(buf)
}

/// The keyframes a Matroska file lists for its picture, in seconds.
/// `None` when the file is not Matroska or carries no index.
fn matroska_keyframes(path: &Path) -> io::Result<Option<Vec<f64>>> {
    let mut file = File::open(path)?;
    let Some((EBML, size)) = header(&mut file)? else {
        return Ok(None);
    };
    file.seek(SeekFrom::Current(size as i64))?;
    let Some((SEGMENT_ELEMENT, _)) = header(&mut file)? else {
        return Ok(None);
    };
    let origin = file.stream_position()?;

    let (mut scale, mut picture, mut index_at, mut index) = (1_000_000, None, None, None);
    // What comes before the first cluster says where everything else is.
    while let Some((id, size)) = header(&mut file)? {
        match id {
            SEEK_HEAD => {
                for (_, seek) in elements(&content(&mut file, size)?)
                    .into_iter()
                    .filter(|(id, _)| *id == SEEK)
                {
                    if child(seek, SEEK_ID) == Some(CUES) {
                        index_at = child(seek, SEEK_POSITION).map(|position| origin + position);
                    }
                }
            }
            INFO => scale = child(&content(&mut file, size)?, TIMESTAMP_SCALE).unwrap_or(scale),
            TRACKS => {
                let tracks = content(&mut file, size)?;
                picture = elements(&tracks)
                    .into_iter()
                    .filter(|(id, track)| *id == TRACK_ENTRY && child(track, TRACK_TYPE) == Some(1))
                    .find_map(|(_, track)| child(track, TRACK_NUMBER));
            }
            CUES => index = Some(content(&mut file, size)?),
            CLUSTER => break,
            _ => {
                file.seek(SeekFrom::Current(size as i64))?;
            }
        }
    }
    if index.is_none() {
        let Some(at) = index_at else { return Ok(None) };
        file.seek(SeekFrom::Start(at))?;
        let Some((CUES, size)) = header(&mut file)? else {
            return Ok(None);
        };
        index = Some(content(&mut file, size)?);
    }
    let (Some(index), Some(picture)) = (index, picture) else {
        return Ok(None);
    };

    let keyframes: Vec<f64> = elements(&index)
        .into_iter()
        .filter(|(id, point)| {
            *id == CUE_POINT
                && elements(point)
                    .into_iter()
                    .any(|(id, place)| id == CUE_TRACK_POSITIONS && child(place, CUE_TRACK) == Some(picture))
        })
        .filter_map(|(_, point)| child(point, CUE_TIME))
        .map(|ticks| ticks as f64 * scale as f64 / 1e9)
        .collect();
    Ok((!keyframes.is_empty()).then_some(keyframes))
}

#[cfg(test)]
mod tests {
    use super::{elements, number, plan};

    #[test]
    fn segments_end_at_the_first_keyframe_after_six_seconds() {
        let keyframes = vec![0.0, 2.5, 5.9, 6.5, 9.0, 12.4, 12.6, 30.0, 31.0];
        assert_eq!(plan(keyframes), [0.0, 6.5, 12.6, 30.0]);
        // Of two keyframes a breath apart, only the second can start a segment.
        assert_eq!(plan(vec![0.0, 7.958, 8.0, 14.5]), [0.0, 8.0, 14.5]);
        // A film whose first keyframe is not at its very start still starts at zero.
        assert_eq!(plan(vec![0.4, 7.0]), [0.0, 7.0]);
        assert_eq!(plan(Vec::new()), [0.0]);
    }

    #[test]
    fn matroska_numbers_and_elements_are_read() {
        assert_eq!(number(&[0x1A, 0x45, 0xDF, 0xA3], true), Some((0x1A45_DFA3, 4)));
        assert_eq!(number(&[0x81], false), Some((1, 1)));
        assert_eq!(number(&[0x40, 0x02], false), Some((2, 2)));
        // A cue point: its time (0x0BB8 = 3000) and a track position that is cut short.
        let cue = [0xB3, 0x82, 0x0B, 0xB8, 0xB7, 0x85, 0xF7];
        assert_eq!(elements(&cue), [(0xB3, &[0x0B, 0xB8][..])]);
    }
}
