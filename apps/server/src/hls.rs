//! A film the browser cannot open as it is, served as HLS: a playlist that lists the
//! whole film from the start, and segments made as they are asked for.
//!
//! One ffmpeg repackages the file from the segment that is wanted, picture copied,
//! and writes fragments that each start at a keyframe. They are gathered here into
//! the segments the playlist promised and given the time they have in the film,
//! whichever point ffmpeg started from. ffmpeg is held back when it is far enough
//! ahead of the viewer, started again elsewhere when they jump, and stopped when
//! nobody has asked for anything in a while.

use std::{
    collections::HashMap,
    fmt::Write as _,
    ops::Range,
    path::PathBuf,
    process::Stdio,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use tokio::{
    fs::File,
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader, BufWriter},
    process::Command,
    sync::{watch, Notify},
    task::JoinHandle,
    time::timeout,
};

/// How many finished segments wait ahead of the last one asked for.
const AHEAD: usize = 5;
/// Segments this far behind the viewer are deleted.
const BEHIND: usize = 2;
/// A segment about to be made is waited for; one further away is worth a new start.
const WITHIN_REACH: usize = 2;
/// With nothing asked for this long, ffmpeg is stopped and its segments deleted.
const IDLE: Duration = Duration::from_secs(120);
/// How long a request waits for its segment.
const PATIENCE: Duration = Duration::from_secs(30);
/// A fragment starts a segment when it is this close to the segment's start, in seconds.
const NEAR: f64 = 0.05;

/// What is being repackaged, and how.
#[derive(Clone, PartialEq)]
pub struct Source {
    pub video: i64,
    pub path: PathBuf,
    /// Position among the file's audio tracks.
    pub audio: usize,
    /// The audio is copied as it is; otherwise it becomes stereo AAC.
    pub keep_audio: bool,
    pub hevc: bool,
    /// The start of each segment, in seconds.
    pub cuts: Arc<Vec<f64>>,
}

/// The playlist of a whole film: every segment and how long it lasts.
pub fn playlist(cuts: &[f64], duration: f64) -> String {
    let ends = cuts
        .iter()
        .skip(1)
        .copied()
        .chain([duration.max(cuts[cuts.len() - 1] + 0.1)]);
    let lengths: Vec<f64> = cuts.iter().zip(ends).map(|(start, end)| end - start).collect();
    let longest = lengths.iter().fold(0.0_f64, |a, b| a.max(*b)).ceil();
    let mut list = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{longest}\n#EXT-X-MEDIA-SEQUENCE:0\n\
         #EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-MAP:URI=\"init.mp4\"\n"
    );
    for (n, length) in lengths.iter().enumerate() {
        let _ = write!(list, "#EXTINF:{length:.3},\n{n}.m4s\n");
    }
    list + "#EXT-X-ENDLIST\n"
}

/// What each viewer is being served. One film at a time each: starting another stops the first.
pub struct Hls {
    root: PathBuf,
    runs: Mutex<HashMap<i64, Arc<Run>>>,
    made: AtomicU64,
}

impl Hls {
    /// Segments are short-lived: they go to the temporary folder, emptied of an earlier run's.
    pub fn new() -> Self {
        let root = std::env::temp_dir().join("flux-hls");
        std::fs::remove_dir_all(&root).ok();
        Self {
            root,
            runs: Mutex::default(),
            made: AtomicU64::new(0),
        }
    }

    pub fn run(&self, user: i64, source: Source) -> Arc<Run> {
        let mut runs = self.runs.lock().expect("hls lock poisoned");
        if let Some(run) = runs.get(&user).filter(|run| run.source == source) {
            return run.clone();
        }
        let dir = self.root.join(self.made.fetch_add(1, Ordering::Relaxed).to_string());
        let run = Arc::new(Run {
            source,
            dir,
            wanted: Arc::default(),
            asked: Arc::default(),
            pass: tokio::sync::Mutex::default(),
            passes: AtomicU64::new(0),
        });
        runs.insert(user, run.clone());
        run
    }
}

/// One film being served to one viewer.
pub struct Run {
    source: Source,
    dir: PathBuf,
    /// The last segment asked for.
    wanted: Arc<AtomicUsize>,
    asked: Arc<Notify>,
    pass: tokio::sync::Mutex<Option<Pass>>,
    passes: AtomicU64,
}

/// One ffmpeg, from the segment it started at onwards.
struct Pass {
    dir: PathBuf,
    made: watch::Receiver<Made>,
    work: JoinHandle<()>,
}

#[derive(Clone, Copy)]
struct Made {
    /// Every segment from the one the pass started at up to this one is finished.
    next: usize,
    over: bool,
}

impl Drop for Pass {
    fn drop(&mut self) {
        // Stopping the work drops ffmpeg, which is killed.
        self.work.abort();
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.pass.get_mut().take();
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

impl Run {
    /// The file of segment `n`, or of the header all segments share, once it is written.
    pub async fn file(&self, segment: Option<usize>) -> anyhow::Result<PathBuf> {
        for _ in 0..3 {
            let mut pass = self.pass.lock().await;
            if let Some(n) = segment {
                self.wanted.store(n, Ordering::Relaxed);
                self.asked.notify_one();
            }
            let path = match (segment, &*pass) {
                (None, _) => Some(self.dir.join("init.mp4")),
                (Some(n), Some(pass)) => Some(pass.dir.join(format!("{n}.m4s"))),
                (Some(_), None) => None,
            };
            if let Some(path) = path.filter(|path| path.exists()) {
                return Ok(path);
            }
            let coming = pass.as_ref().is_some_and(|pass| {
                let made = *pass.made.borrow();
                // A segment behind what is finished and no longer there was deleted: it is made again.
                !made.over && segment.is_none_or(|n| made.next <= n && n <= made.next + WITHIN_REACH)
            });
            if !coming {
                pass.take();
                *pass = Some(self.start(segment.unwrap_or(0)));
            }
            let mut made = pass.as_ref().expect("a pass was just started").made.clone();
            drop(pass);
            // Until this segment is finished, or ffmpeg is: the next turn looks at which.
            let arrived = async {
                while made.changed().await.is_ok() {
                    let made = *made.borrow();
                    if made.over || segment.is_none_or(|n| n < made.next) {
                        break;
                    }
                }
            };
            timeout(PATIENCE, arrived).await?;
        }
        anyhow::bail!("video {} could not be repackaged", self.source.video)
    }

    fn start(&self, from: usize) -> Pass {
        let dir = self.dir.join(self.passes.fetch_add(1, Ordering::Relaxed).to_string());
        let (tell, made) = watch::channel(Made {
            next: from,
            over: false,
        });
        let work = Work {
            source: self.source.clone(),
            header: self.dir.join("init.mp4"),
            dir: dir.clone(),
            from,
            wanted: self.wanted.clone(),
            asked: self.asked.clone(),
            tell,
            swept: AtomicUsize::new(from),
        };
        let video = self.source.video;
        let work = tokio::spawn(async move {
            if let Err(e) = work.run().await {
                tracing::warn!("video {video} not repackaged from segment {from}: {e:#}");
            }
        });
        Pass { dir, made, work }
    }
}

struct Work {
    source: Source,
    header: PathBuf,
    dir: PathBuf,
    from: usize,
    wanted: Arc<AtomicUsize>,
    asked: Arc<Notify>,
    tell: watch::Sender<Made>,
    /// Segments before this one are already deleted.
    swept: AtomicUsize,
}

impl Work {
    async fn run(&self) -> anyhow::Result<()> {
        let done = self.repackage().await;
        self.tell.send_modify(|made| made.over = true);
        // What was made stays for as long as someone keeps asking.
        while timeout(IDLE, self.asked.notified()).await.is_ok() {}
        tokio::fs::remove_dir_all(&self.dir).await.ok();
        done
    }

    async fn repackage(&self) -> anyhow::Result<()> {
        let Source {
            path,
            audio,
            keep_audio,
            hevc,
            cuts,
            ..
        } = &self.source;
        tokio::fs::create_dir_all(&self.dir).await?;
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-v", "error", "-nostdin"]);
        if self.from > 0 {
            // ffmpeg looks for a keyframe up to 0.13 s before the time it is given when pictures
            // are stored out of order. `cuts` has no other keyframe this close after one.
            cmd.args(["-ss", &format!("{:.3}", cuts[self.from] + 0.14)]);
        }
        cmd.arg("-i")
            .arg(path)
            .args(["-map", "0:v:0", "-map", &format!("0:a:{audio}")])
            .args(["-map_chapters", "-1", "-map_metadata", "-1", "-c:v", "copy"]);
        if *hevc {
            // Apple players only take HEVC under this name.
            cmd.args(["-tag:v", "hvc1"]);
        }
        // The header is written before any sound, except for AC-3 and E-AC-3, whose
        // description is only known from their first packets: it waits for them.
        let header = if *keep_audio {
            cmd.args(["-c:a", "copy"]);
            "delay_moov"
        } else {
            cmd.args(["-c:a", "aac", "-ac", "2", "-b:a", "192k"]);
            "empty_moov"
        };
        let mut child = cmd
            .args(["-movflags", &format!("frag_keyframe+{header}+default_base_moof")])
            .args(["-f", "mp4", "pipe:1"])
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("ffmpeg has no stdout"))?;
        let mut stream = BufReader::with_capacity(1 << 18, stdout);

        // Everything before the first fragment is the header.
        let mut head = Vec::new();
        let mut clocks: Option<Clocks> = None;
        let mut segment: Option<(usize, BufWriter<File>)> = None;
        while let Some((kind, size, start)) = box_start(&mut stream).await? {
            match &kind {
                b"moof" => {
                    let mut fragment = start;
                    (&mut stream).take(size).read_to_end(&mut fragment).await?;
                    if clocks.is_none() {
                        clocks = Some(Clocks::read(&mut head, &fragment)?);
                        if !self.header.exists() {
                            let partial = self.header.with_extension("part");
                            tokio::fs::write(&partial, &head).await?;
                            tokio::fs::rename(&partial, &self.header).await?;
                        }
                    }
                    let clocks = clocks.as_ref().expect("the clocks were just read");
                    let since = clocks.place(&mut fragment, cuts[self.from] - cuts[0])?;
                    let at = cuts[self.from] + since;
                    let reached = cuts.partition_point(|cut| *cut <= at + NEAR).max(1) - 1;
                    let current = segment.as_ref().map(|(n, _)| *n);
                    if current.is_none_or(|n| reached > n) {
                        self.finish(segment.take()).await?;
                        let n = reached.max(self.from);
                        if !self.wait_until_wanted(n).await {
                            return Ok(());
                        }
                        let file = File::create(self.dir.join(format!("{n}.part"))).await?;
                        segment = Some((n, BufWriter::with_capacity(1 << 18, file)));
                    }
                    let (_, file) = segment.as_mut().expect("a segment is open");
                    file.write_all(&fragment).await?;
                }
                b"mdat" if segment.is_some() => {
                    let (_, file) = segment.as_mut().expect("a segment is open");
                    file.write_all(&start).await?;
                    tokio::io::copy(&mut (&mut stream).take(size), file).await?;
                }
                _ if clocks.is_none() => {
                    head.extend(start);
                    (&mut stream).take(size).read_to_end(&mut head).await?;
                }
                // The index ffmpeg writes at the end is of no use to a player of segments.
                _ => {
                    tokio::io::copy(&mut (&mut stream).take(size), &mut tokio::io::sink()).await?;
                }
            }
        }
        self.finish(segment.take()).await?;
        let status = child.wait().await?;
        anyhow::ensure!(status.success(), "ffmpeg ended with {status}");
        Ok(())
    }

    /// Closes a segment and puts it where requests look; the ones far behind the viewer go.
    async fn finish(&self, segment: Option<(usize, BufWriter<File>)>) -> anyhow::Result<()> {
        let Some((n, mut file)) = segment else { return Ok(()) };
        file.flush().await?;
        drop(file);
        tokio::fs::rename(self.dir.join(format!("{n}.part")), self.dir.join(format!("{n}.m4s"))).await?;
        self.tell.send_modify(|made| made.next = n + 1);
        let keep_from = self.wanted.load(Ordering::Relaxed).saturating_sub(BEHIND).min(n);
        for old in self.swept.load(Ordering::Relaxed)..keep_from {
            tokio::fs::remove_file(self.dir.join(format!("{old}.m4s"))).await.ok();
        }
        self.swept.fetch_max(keep_from, Ordering::Relaxed);
        Ok(())
    }

    /// Holds ffmpeg back while it is far enough ahead. False when nobody came back for more.
    async fn wait_until_wanted(&self, n: usize) -> bool {
        while n > self.wanted.load(Ordering::Relaxed) + AHEAD {
            if timeout(IDLE, self.asked.notified()).await.is_err() {
                return false;
            }
        }
        true
    }
}

/// The type of the next box, how many bytes of it are still to be read, and the bytes
/// of its start that already were.
async fn box_start(stream: &mut (impl AsyncRead + Unpin)) -> anyhow::Result<Option<([u8; 4], u64, Vec<u8>)>> {
    let mut start = vec![0; 8];
    if let Err(e) = stream.read_exact(&mut start).await {
        return if e.kind() == std::io::ErrorKind::UnexpectedEof {
            Ok(None)
        } else {
            Err(e.into())
        };
    }
    let mut size = u64::from(u32::from_be_bytes([start[0], start[1], start[2], start[3]]));
    if size == 1 {
        // A box over 4 GB carries its size after its type.
        start.resize(16, 0);
        stream.read_exact(&mut start[8..]).await?;
        size = u64::from_be_bytes(start[8..].try_into().expect("eight bytes were read"));
    }
    let left = size
        .checked_sub(start.len() as u64)
        .ok_or_else(|| anyhow::anyhow!("a box shorter than its own start"))?;
    Ok(Some(([start[4], start[5], start[6], start[7]], left, start)))
}

/// The boxes directly inside `buf[within]`, as `(type, where its content is)`.
fn boxes(buf: &[u8], within: Range<usize>) -> Vec<([u8; 4], Range<usize>)> {
    let mut found = Vec::new();
    let mut at = within.start;
    while at + 8 <= within.end {
        let size = u32::from_be_bytes(buf[at..at + 4].try_into().expect("four bytes")) as usize;
        if size < 8 || at + size > within.end {
            break;
        }
        found.push((buf[at + 4..at + 8].try_into().expect("four bytes"), at + 8..at + size));
        at += size;
    }
    found
}

fn inside(buf: &[u8], within: Range<usize>, kind: &[u8; 4]) -> Option<Range<usize>> {
    boxes(buf, within)
        .into_iter()
        .find(|(found, _)| found == kind)
        .map(|(_, content)| content)
}

fn number(buf: &[u8], at: usize, wide: bool) -> anyhow::Result<u64> {
    let bytes = buf.get(at..at + if wide { 8 } else { 4 });
    let bytes = bytes.ok_or_else(|| anyhow::anyhow!("a box cut short"))?;
    Ok(bytes.iter().fold(0, |n, byte| n << 8 | u64::from(*byte)))
}

/// What a pass of ffmpeg says about time, and how to turn it into the film's own.
///
/// ffmpeg counts from wherever it started. Its first picture is the keyframe the pass
/// was started at, so every time in the pass can be told from that one.
struct Clocks {
    tracks: HashMap<u64, Track>,
    picture: u64,
    /// When the pass shows its first picture, by its own count, in seconds.
    origin: f64,
}

struct Track {
    /// Ticks per second.
    scale: u64,
    /// What the header's edit list adds to this track's times, in seconds. Players are given
    /// the header of one pass only, so the edit is taken out of it and applied here.
    edit: f64,
}

/// One track's part of a fragment.
struct Stretch {
    track: u64,
    /// When its first sample is decoded, in the track's ticks, and where that is written.
    time: u64,
    at: usize,
    wide: bool,
    /// How long after that the first sample is shown, in ticks.
    delay: i64,
}

/// Times in the segments start this many seconds in, so that a picture decoded before
/// it is shown never needs a time below zero.
const LEAD: f64 = 1.0;

impl Clocks {
    /// Reads the header of a pass and its first fragment, and takes the edit lists out of the header.
    fn read(head: &mut [u8], first: &[u8]) -> anyhow::Result<Self> {
        let missing = || anyhow::anyhow!("ffmpeg wrote a header without tracks");
        let movie = inside(head, 0..head.len(), b"moov").ok_or_else(missing)?;
        let about = inside(head, movie.clone(), b"mvhd").ok_or_else(missing)?;
        let movie_scale = number(head, about.start + if head[about.start] == 1 { 20 } else { 12 }, false)?.max(1);
        let (mut tracks, mut picture) = (HashMap::new(), None);
        for (_, track) in boxes(head, movie).into_iter().filter(|(kind, _)| kind == b"trak") {
            let about = inside(head, track.clone(), b"tkhd").ok_or_else(missing)?;
            let media = inside(head, track.clone(), b"mdia").ok_or_else(missing)?;
            let clock = inside(head, media.clone(), b"mdhd").ok_or_else(missing)?;
            let handler = inside(head, media, b"hdlr").ok_or_else(missing)?;
            // The first version of these boxes keeps dates in four bytes, the second in eight.
            let id = number(head, about.start + if head[about.start] == 1 { 20 } else { 12 }, false)?;
            let scale = number(head, clock.start + if head[clock.start] == 1 { 20 } else { 12 }, false)?.max(1);
            let mut edit = 0.0;
            if let Some(edits) = inside(head, track, b"edts") {
                if let Some(list) = inside(head, edits.clone(), b"elst") {
                    let wide = head[list.start] == 1;
                    let (size, step) = if wide { (8, 20) } else { (4, 12) };
                    for entry in 0..number(head, list.start + 4, false)? as usize {
                        let at = list.start + 8 + entry * step;
                        let lasts = number(head, at, wide)?;
                        let from = number(head, at + size, wide)?;
                        let empty = if wide {
                            from == u64::MAX
                        } else {
                            from == u64::from(u32::MAX)
                        };
                        if empty {
                            edit += lasts as f64 / movie_scale as f64;
                        } else {
                            edit -= from as f64 / scale as f64;
                            break;
                        }
                    }
                }
                head[edits.start - 4..edits.start].copy_from_slice(b"free");
            }
            tracks.insert(id, Track { scale, edit });
            if head.get(handler.start + 8..handler.start + 12) == Some(b"vide") {
                picture = Some(id);
            }
        }
        let picture = picture.ok_or_else(missing)?;
        let shown = &tracks[&picture];
        let origin = stretches(first)?
            .into_iter()
            .find(|stretch| stretch.track == picture)
            .map_or(0.0, |first| {
                (first.time as i64 + first.delay) as f64 / shown.scale as f64 + shown.edit
            });
        Ok(Self {
            tracks,
            picture,
            origin,
        })
    }

    /// Gives a fragment the time it has in the film, `offset` seconds being where this pass
    /// started. Says how many seconds into the pass the fragment's picture is shown.
    fn place(&self, fragment: &mut [u8], offset: f64) -> anyhow::Result<f64> {
        let mut since = f64::MIN; // A fragment without picture belongs with the one before it.
        for Stretch {
            track,
            time,
            at,
            wide,
            delay,
        } in stretches(fragment)?
        {
            let Some(Track { scale, edit }) = self.tracks.get(&track) else {
                continue;
            };
            // Every track is moved by the same amount, so sound and picture stay together.
            let moved = ((edit - self.origin + offset + LEAD) * *scale as f64).round() as i64;
            let placed = (time as i64 + moved).max(0) as u64;
            if wide {
                fragment[at..at + 8].copy_from_slice(&placed.to_be_bytes());
            } else {
                fragment[at..at + 4].copy_from_slice(&(placed as u32).to_be_bytes());
            }
            if track == self.picture {
                since = (time as i64 + delay) as f64 / *scale as f64 + edit - self.origin;
            }
        }
        Ok(since)
    }
}

/// What a fragment holds of each track.
fn stretches(fragment: &[u8]) -> anyhow::Result<Vec<Stretch>> {
    let mut found = Vec::new();
    let Some(moof) = inside(fragment, 0..fragment.len(), b"moof") else {
        return Ok(found);
    };
    for (_, part) in boxes(fragment, moof).into_iter().filter(|(kind, _)| kind == b"traf") {
        let (Some(about), Some(time)) = (
            inside(fragment, part.clone(), b"tfhd"),
            inside(fragment, part.clone(), b"tfdt"),
        ) else {
            continue;
        };
        // The samples' list says, for each, only what its flags announce, in a fixed order;
        // the delay before a sample is shown comes last.
        let mut delay = 0;
        if let Some(samples) = inside(fragment, part, b"trun") {
            let flags = number(fragment, samples.start, false)?;
            if flags & 0x800 != 0 {
                let before = [0x1, 0x4, 0x100, 0x200, 0x400]
                    .iter()
                    .filter(|flag| flags & **flag != 0)
                    .count();
                delay = i64::from(number(fragment, samples.start + 8 + 4 * before, false)? as u32 as i32);
            }
        }
        let wide = fragment[time.start] == 1;
        found.push(Stretch {
            track: number(fragment, about.start + 4, false)?,
            time: number(fragment, time.start + 4, wide)?,
            at: time.start + 4,
            wide,
            delay,
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{playlist, stretches, Clocks, LEAD};

    fn boxed(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        [&(content.len() as u32 + 8).to_be_bytes()[..], kind, content].concat()
    }

    /// A fragment with, for each track, its id, its time and how long its first sample waits to be shown.
    fn fragment(tracks: &[(u32, u64, u32)]) -> Vec<u8> {
        let parts: Vec<u8> = tracks
            .iter()
            .flat_map(|(id, time, delay)| {
                let about = boxed(b"tfhd", &[&[0; 4][..], &id.to_be_bytes()].concat());
                let time = boxed(b"tfdt", &[&[1, 0, 0, 0][..], &time.to_be_bytes()].concat());
                // One sample: a data offset, then its size and its delay.
                let samples = [&[0, 0, 0x0A, 0x01, 0, 0, 0, 1][..], &[0; 8], &delay.to_be_bytes()].concat();
                boxed(b"traf", &[about, time, boxed(b"trun", &samples)].concat())
            })
            .collect();
        boxed(b"moof", &parts)
    }

    /// A track, with an edit list that starts it `skipped` ticks in.
    fn track(id: u32, scale: u32, handler: &[u8; 4], skipped: u32) -> Vec<u8> {
        let about = boxed(b"tkhd", &[&[0; 12][..], &id.to_be_bytes()].concat());
        let clock = boxed(b"mdhd", &[&[0; 12][..], &scale.to_be_bytes()].concat());
        let handler = boxed(b"hdlr", &[&[0; 8][..], handler].concat());
        let list = [
            &[0, 0, 0, 0, 0, 0, 0, 1][..],
            &[0; 4],
            &skipped.to_be_bytes(),
            &[0, 1, 0, 0],
        ]
        .concat();
        let edits = boxed(b"edts", &boxed(b"elst", &list));
        boxed(
            b"trak",
            &[about, edits, boxed(b"mdia", &[clock, handler].concat())].concat(),
        )
    }

    #[test]
    fn a_playlist_lists_the_whole_film() {
        let list = playlist(&[0.0, 6.5, 12.6], 20.0);
        assert!(list.contains("#EXT-X-TARGETDURATION:8\n"));
        assert!(list.contains("#EXTINF:6.500,\n0.m4s\n#EXTINF:6.100,\n1.m4s\n#EXTINF:7.400,\n2.m4s\n#EXT-X-ENDLIST"));
    }

    #[test]
    fn a_fragment_is_given_its_time_in_the_film() {
        let about = boxed(b"mvhd", &[&[0; 12][..], &1000_u32.to_be_bytes()].concat());
        let mut head = boxed(
            b"moov",
            &[about, track(1, 90_000, b"vide", 9_000), track(2, 48_000, b"soun", 0)].concat(),
        );
        // ffmpeg started this pass 1000 s into the film. Its first picture is decoded at 0 by its
        // count and shown 0.2 s later; the header takes 0.1 s back, so it is shown at 0.1 s.
        let clocks = Clocks::read(&mut head, &fragment(&[(1, 0, 18_000), (2, 4_800, 0)])).unwrap();
        assert!(
            !head.windows(4).any(|kind| kind == b"edts"),
            "the edit lists are taken out of the header"
        );

        // Two seconds on, a picture shown 0.3 s after it is decoded.
        let mut later = fragment(&[(1, 180_000 - 9_000, 27_000), (2, 4_800 + 96_000, 0)]);
        assert_eq!(clocks.place(&mut later, 1000.0).unwrap(), 2.0);
        let placed: Vec<_> = stretches(&later)
            .unwrap()
            .into_iter()
            .map(|part| (part.track, part.time))
            .collect();
        let lead = LEAD as u64;
        // The picture is decoded 0.3 s before 1002 s; the sound, which began with the picture, is at 1002 s.
        assert_eq!(
            placed,
            [(1, (1002 + lead) * 90_000 - 27_000), (2, (1002 + lead) * 48_000)]
        );
    }
}
