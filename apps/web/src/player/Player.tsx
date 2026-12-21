import { useQuery, useQueryClient } from "@tanstack/react-query";
import type Hls from "hls.js";
import {
  AudioLines,
  Captions,
  ChevronDown,
  ChevronLeft,
  Gauge,
  ListVideo,
  LoaderCircle,
  Maximize,
  Minimize,
  Pause,
  PictureInPicture2,
  Play,
  RotateCcw,
  RotateCw,
  SkipForward,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { cuesQuery, type Media, mediaQuery, type SubtitlePrefs, saveProgress, stillUrl } from "../api";
import { clock, langName } from "../format";
import { useSubtitlePrefs, useUser } from "../session";
import { type Playable, type PlayerMode, usePlayer } from "./context";
import { EpisodePanel } from "./EpisodePanel";
import { Scrubber } from "./Scrubber";
import { SubtitlePanel } from "./SubtitlePanel";
import { loadOffset, saveOffset, textAt, trackFor } from "./subtitles";
import { useSeekHold } from "./useSeekHold";

interface Props {
  item: Playable;
  /** What plays when this one ends. */
  next: Playable | undefined;
  mode: PlayerMode;
}

export default function Player(props: Props) {
  // Asked again each time: where the user left off is part of the answer.
  const media = useQuery({ ...mediaQuery(props.item.videoId), staleTime: 0, refetchOnWindowFocus: false });
  if (media.error) return <p className="player-message">This video could not be opened.</p>;
  if (!media.data || media.isFetching) return <p className="player-message">Opening…</p>;
  return <Playback {...props} media={media.data} />;
}

/** "Français 5.1": the language and layout, not the encoder's own description. */
function trackLabel(track: Media["audio"][number]): string {
  const layout = { 1: "mono", 2: "stereo", 6: "5.1", 8: "7.1" }[track.channels ?? 0];
  const name = track.lang && track.lang !== "und" ? langName(track.lang) : (track.title ?? "Unknown");
  return layout ? `${name} ${layout}` : name;
}

const SIZE_SCALE = { S: 0.8, M: 1, L: 1.25 } as const;
const SPEEDS = [0.75, 1, 1.25, 1.5, 2];

/** Volume is a habit of the room, not of one film: it is kept on the device. */
function loadSound(): { volume: number; muted: boolean } {
  try {
    const saved = JSON.parse(localStorage.getItem("flux.sound") ?? "{}");
    return { volume: typeof saved.volume === "number" ? saved.volume : 1, muted: saved.muted === true };
  } catch {
    return { volume: 1, muted: false };
  }
}

/** How a browser names, inside MP4, the audio the server can pass through untouched. */
const MP4_AUDIO: Record<string, string> = { aac: "mp4a.40.2", ac3: "ac-3", eac3: "ec-3" };

function canDecode(codec: string | undefined): boolean {
  const name = codec && MP4_AUDIO[codec];
  return !!name && document.createElement("video").canPlayType(`audio/mp4; codecs="${name}"`) !== "";
}

// A reload can beat the final progress PUT, and the server deliberately skips
// very short starts and credits. Only this tab and viewer get the exact seek.
function reloadPosition(key: string, media: Media) {
  try {
    const navigation = performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined;
    const saved = JSON.parse(sessionStorage.getItem("flux.reload") ?? "null");
    if (
      navigation?.type === "reload" &&
      saved?.key === key &&
      Date.now() - saved.at < 60_000 &&
      saved.position > 0 &&
      saved.position < media.playback.duration
    )
      return Number(saved.position);
  } catch {
    // Storage can be disabled.
  }
  return media.resumeAt;
}

function Playback({ item, next, media, mode }: Props & { media: Media }) {
  const player = usePlayer();
  const queryClient = useQueryClient();
  const video = useRef<HTMLVideoElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const { videoId } = item;
  const { duration } = media.playback;
  const reloadKey = `${useUser().id}:${videoId}`;
  const [resumeAt] = useState(() => reloadPosition(reloadKey, media));
  // The film's own language plays, whatever the file puts first.
  const [audio, setAudio] = useState(media.audioDefault);
  const [time, setTime] = useState(resumeAt);
  const [paused, setPaused] = useState(false);
  const [waiting, setWaiting] = useState(true);
  const [idle, setIdle] = useState(false);
  const [panel, setPanel] = useState<"subtitles" | "episodes" | "speed" | null>(null);
  const speedButton = useRef<HTMLButtonElement>(null);
  const [speed, setSpeed] = useState(1);
  const [sound, setSound] = useState(loadSound);
  // Full screen outlives the episode: the next one opens already in it.
  const [fullscreen, setFullscreen] = useState(() => document.fullscreenElement !== null);
  const flip = useCallback((name: NonNullable<typeof panel>) => setPanel((open) => (open === name ? null : name)), []);

  // A file the browser opens as it is plays with its first audio track. Anything else comes
  // as HLS, picture untouched. Audio this browser can decode is sent as it is too; the rest
  // becomes stereo AAC on the way. A browser can be wrong about what it decodes: after an
  // error the stream is asked again as AAC.
  const [keepFailed, setKeepFailed] = useState(false);
  const [failed, setFailed] = useState(false);
  const packaged = media.playback.mode === "remux" || audio !== 0;
  const keep = !keepFailed && canDecode(media.audio[audio]?.codec);
  const src = packaged
    ? `/api/videos/${videoId}/hls/${audio}${keep ? "k" : ""}/index.m3u8`
    : `/api/videos/${videoId}/stream`;
  const now = useCallback(() => video.current?.currentTime ?? 0, []);
  // Kept in a ref so the last position is still known once the video is gone.
  const position = useRef(resumeAt);

  const fail = useCallback(() => (keep ? setKeepFailed(true) : setFailed(true)), [keep]);

  // The stream starts where the film is: where it was left, or where it was when the audio changed.
  useEffect(() => {
    const v = video.current;
    if (!v) return;
    const from = position.current;
    // Safari plays HLS itself, and is the better judge of what it can decode.
    const itself =
      !packaged || (navigator.vendor.startsWith("Apple") && v.canPlayType("application/vnd.apple.mpegurl"));
    if (itself) {
      const start = () => {
        if (from) v.currentTime = from;
      };
      v.addEventListener("loadedmetadata", start, { once: true });
      v.src = src;
      return () => v.removeEventListener("loadedmetadata", start);
    }
    let gone = false;
    let hls: Hls | undefined;
    void import("hls.js/light").then(({ default: Hls }) => {
      if (gone) return;
      // The segments need no conversion, so nothing is worth a worker (which the page's policy forbids).
      hls = new Hls({ startPosition: from, manifestLoadingTimeOut: 60_000, enableWorker: false });
      let recovered = false;
      hls.on(Hls.Events.ERROR, (_, problem) => {
        if (!problem.fatal) return;
        // One decoding hiccup can be got over; a second one, or anything else, cannot.
        if (problem.type === Hls.ErrorTypes.MEDIA_ERROR && !recovered) {
          recovered = true;
          hls?.recoverMediaError();
        } else fail();
      });
      hls.loadSource(src);
      hls.attachMedia(v);
    });
    return () => {
      gone = true;
      hls?.destroy();
    };
  }, [src, packaged, fail]);

  const seek = useCallback(
    (to: number) => {
      const t = Math.min(Math.max(0, to), Math.max(0, duration - 2));
      setTime(t);
      if (video.current) video.current.currentTime = t;
    },
    [duration],
  );

  const { target: seekTarget, start, finish, button } = useSeekHold(video, duration, seek);

  const toggle = useCallback(() => {
    const v = video.current;
    if (v) void (v.paused ? v.play() : v.pause());
  }, []);

  const toggleFullscreen = useCallback(() => {
    // The player's own element goes full screen, not this episode's: it stays when the next one starts.
    const host = stage.current?.parentElement;
    if (host)
      void (host.ownerDocument.fullscreenElement ? host.ownerDocument.exitFullscreen() : host.requestFullscreen());
  }, []);

  const changeSound = useCallback((patch: Partial<typeof sound>) => {
    setSound((prev) => {
      const next = { ...prev, ...patch };
      localStorage.setItem("flux.sound", JSON.stringify(next));
      return next;
    });
  }, []);

  // The element forgets its volume and speed each time it gets a new stream.
  // biome-ignore lint/correctness/useExhaustiveDependencies: also runs when the stream changes
  useEffect(() => {
    const v = video.current;
    if (!v) return;
    v.volume = sound.volume;
    v.muted = sound.muted;
    v.playbackRate = speed;
  }, [sound, speed, src]);

  useEffect(() => {
    const doc = stage.current?.ownerDocument ?? document;
    const onChange = () => setFullscreen(doc.fullscreenElement !== null);
    doc.addEventListener("fullscreenchange", onChange);
    return () => doc.removeEventListener("fullscreenchange", onChange);
  }, []);

  // --- Subtitles -----------------------------------------------------------
  const [prefs, setPrefs] = useSubtitlePrefs();
  const [offset, setOffset] = useState(() => loadOffset(videoId));
  // A film in the viewer's own language plays without subtitles, unless they ask for them on this film.
  const [asked, setAsked] = useState(false);
  const own = prefs.main !== null && media.audio[audio]?.spoken === prefs.main;
  const shown = own && !asked ? { ...prefs, main: null, second: null } : prefs;
  const mainTrack = trackFor(media.subtitles, shown.main);
  const secondTrack = trackFor(media.subtitles, shown.second);
  const mainCues = useQuery(cuesQuery(videoId, mainTrack)).data;
  const secondCues = useQuery(cuesQuery(videoId, secondTrack)).data;
  const [lines, setLines] = useState({ main: "", second: "" });

  const updatePrefs = (patch: Partial<SubtitlePrefs>) => {
    // Turning them off again on such a film says nothing about the next one.
    if (own && patch.main === null) return setAsked(false);
    if (own && (patch.main !== undefined || patch.second !== undefined)) setAsked(true);
    setPrefs({ ...prefs, ...patch });
  };
  const updateOffset = (next: number) => {
    const rounded = Math.round(next * 10) / 10;
    setOffset(rounded);
    saveOffset(videoId, rounded);
  };

  useEffect(() => {
    // Driven by the window the video is shown in: the picture-in-picture
    // window keeps animating when the main tab is in the background.
    let frame = 0;
    let view: Window = window;
    const tick = () => {
      const t = now() - offset;
      const next = { main: textAt(mainCues, t), second: textAt(secondCues, t) };
      setLines((prev) => (prev.main === next.main && prev.second === next.second ? prev : next));
      view = video.current?.ownerDocument.defaultView ?? window;
      frame = view.requestAnimationFrame(tick);
    };
    tick();
    return () => view.cancelAnimationFrame(frame);
  }, [mainCues, secondCues, offset, now]);

  // --- Progress ------------------------------------------------------------
  const persist = useCallback(() => {
    if (position.current > 0) saveProgress(videoId, { position: position.current, duration });
  }, [videoId, duration]);

  useEffect(() => {
    const onHide = () => {
      const v = video.current;
      if (!v?.readyState || v.ended) return;
      position.current = v.currentTime;
      persist();
      try {
        sessionStorage.setItem(
          "flux.reload",
          JSON.stringify({ key: reloadKey, position: v.currentTime, at: Date.now() }),
        );
      } catch {
        // The server save still works without session storage.
      }
    };
    try {
      sessionStorage.removeItem("flux.reload");
    } catch {
      // Storage can be disabled.
    }
    window.addEventListener("pagehide", onHide);
    const timer = setInterval(() => !video.current?.paused && persist(), 10_000);
    return () => {
      window.removeEventListener("pagehide", onHide);
      clearInterval(timer);
      persist();
    };
  }, [persist, reloadKey]);

  useEffect(
    () => () => {
      // The pages under the player show progress: refresh them on close.
      for (const key of ["home", "movie", "show"]) void queryClient.invalidateQueries({ queryKey: [key] });
    },
    [queryClient],
  );

  // Moving the video into or out of the picture-in-picture window pauses it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the mode changes
  useEffect(() => {
    const v = video.current;
    if (v && !paused) void v.play().catch(() => setPaused(true));
  }, [mode]);

  // --- Controls ------------------------------------------------------------
  const idleTimer = useRef(0);
  const wake = useCallback(() => {
    setIdle(false);
    clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(() => setIdle(true), 3000);
  }, []);
  useEffect(() => () => clearTimeout(idleTimer.current), []);

  useEffect(() => {
    if (mode !== "full") return finish();
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      // Space is play and pause wherever the focus is; a menu still opens with it.
      const space = e.key === " " && !target.matches("select");
      if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && !target.matches("select, input:not(.scrub input)")) {
        e.preventDefault();
        if (!e.repeat) start(e.key, e.key === "ArrowLeft" ? -10 : 10);
        wake();
        return;
      }
      // Fields and menus keep their other keys, and Enter presses the focused button.
      if (!space && (target.matches("input, select") || (target.matches("button, a") && e.key === "Enter"))) return;
      const actions: Record<string, () => void> = {
        " ": toggle,
        k: toggle,
        ArrowUp: () => changeSound({ volume: Math.min(1, sound.volume + 0.1), muted: false }),
        ArrowDown: () => changeSound({ volume: Math.max(0, sound.volume - 0.1) }),
        m: () => changeSound({ muted: !sound.muted }),
        f: toggleFullscreen,
        p: () => player.setMode("pip"),
        s: () => flip("subtitles"),
        e: () => item.showId !== undefined && flip("episodes"),
        n: player.next,
        Escape: () => {
          if (!panel) return player.setMode("mini");
          if (panel === "speed") speedButton.current?.focus();
          setPanel(null);
        },
      };
      const action = actions[e.key];
      if (!action) return;
      e.preventDefault();
      action();
      wake();
    };
    // Some browsers press a focused button when Space is let go, whatever happened when it went down.
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key === "ArrowLeft" || e.key === "ArrowRight") finish(e.key);
      if (e.key === " " && (e.target as HTMLElement).matches("button, a")) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [mode, toggle, start, finish, player, panel, item.showId, flip, sound, changeSound, toggleFullscreen, wake]);

  useEffect(() => {
    if (panel !== "speed") return;
    const dismiss = (event: Event) => {
      if (!speedButton.current?.parentElement?.contains(event.target as Node)) setPanel(null);
    };
    document.addEventListener("pointerdown", dismiss);
    document.addEventListener("focusin", dismiss);
    return () => {
      document.removeEventListener("pointerdown", dismiss);
      document.removeEventListener("focusin", dismiss);
    };
  }, [panel]);

  const hidden = idle && !paused && !panel && seekTarget === null;
  // Offered while it can still save a few seconds, not in a stretch's last moments.
  const skip = media.skips.find((s) => time >= s.start && time < s.end - 3);
  const full = mode === "full";
  // Where the Next button leads, shown above it: only the full player has the room.
  const preview = full ? next?.episodeId : undefined;
  const silent = sound.muted || sound.volume === 0;
  const VolumeIcon = silent ? VolumeX : sound.volume < 0.5 ? Volume1 : Volume2;
  const subtitleLabel = [shown.main, shown.second]
    .filter((lang) => trackFor(media.subtitles, lang))
    .map((lang) => lang?.toUpperCase())
    .join(" + ");

  return (
    <div ref={stage} className={`stage${hidden ? " stage-idle" : ""}`} onPointerMove={wake} onPointerDown={wake}>
      {/* biome-ignore lint/a11y/useMediaCaption: subtitles are drawn by the player itself */}
      <video
        ref={video}
        autoPlay
        playsInline
        onClick={toggle}
        onDoubleClick={full ? toggleFullscreen : undefined}
        onTimeUpdate={() => {
          // A stream that is only just opening is at zero, which is not where the film is.
          if (video.current?.readyState === 0) return;
          position.current = now();
          setTime(position.current);
        }}
        onError={fail}
        onWaiting={() => setWaiting(true)}
        onPlaying={() => setWaiting(false)}
        onCanPlay={() => setWaiting(false)}
        onEnded={() => {
          persist();
          player.next();
        }}
        onPlay={() => setPaused(false)}
        onPause={() => {
          setPaused(true);
          persist();
        }}
      />

      {failed && <p className="player-message">This browser cannot play this video.</p>}
      {waiting && !failed && <LoaderCircle className="stage-wait" aria-label="Loading" />}

      <div
        className="subtitles"
        style={{ "--sub-scale": SIZE_SCALE[prefs.size] } as React.CSSProperties}
        aria-live="off"
      >
        {lines.second && <p className="subtitle-second">{lines.second}</p>}
        {lines.main && <p className="subtitle-main">{lines.main}</p>}
      </div>

      {full && skip && skip.kind !== "credits" && (
        <button type="button" className="button stage-skip" onClick={() => seek(skip.end)}>
          Skip {skip.kind}
        </button>
      )}
      {full && skip?.kind === "credits" && next && (
        <button type="button" className="button stage-skip" onClick={player.next}>
          Next episode
          <SkipForward aria-hidden="true" />
        </button>
      )}

      <header className="stage-top">
        {full && (
          <button
            type="button"
            className="round"
            aria-label="Keep watching in a corner"
            title="Back (Esc)"
            onClick={() => player.setMode("mini")}
          >
            <ChevronLeft aria-hidden="true" />
          </button>
        )}
        <div className="stage-title">
          <strong>{item.title}</strong>
          {item.detail && <span>{item.detail}</span>}
        </div>
        {!full && (
          <button
            type="button"
            className="round"
            aria-label="Back to the full player"
            title="Full player"
            onClick={() => player.setMode("full")}
          >
            <Maximize aria-hidden="true" />
          </button>
        )}
        {!full && (
          <button type="button" className="round" aria-label="Stop" title="Stop" onClick={player.close}>
            <X aria-hidden="true" />
          </button>
        )}
      </header>

      <footer className="stage-bottom">
        <Scrubber
          videoId={videoId}
          time={time}
          target={seekTarget}
          duration={duration}
          live={!packaged}
          preview={full}
          onSeek={seek}
        />
        <div className="controls">
          <button
            type="button"
            className="round round-main"
            aria-label={paused ? "Play" : "Pause"}
            title={paused ? "Play (Space)" : "Pause (Space)"}
            onClick={toggle}
          >
            {paused ? <Play aria-hidden="true" className="filled" /> : <Pause aria-hidden="true" className="filled" />}
          </button>
          <button
            type="button"
            className="round skip-ten"
            aria-label="Back 10 seconds"
            title="Back 10 seconds (←)"
            {...button(-10)}
          >
            <RotateCcw aria-hidden="true" />
            <small aria-hidden="true">10</small>
          </button>
          <button
            type="button"
            className="round skip-ten"
            aria-label="Forward 10 seconds"
            title="Forward 10 seconds (→)"
            {...button(10)}
          >
            <RotateCw aria-hidden="true" />
            <small aria-hidden="true">10</small>
          </button>
          {next && (
            <span className="next">
              <button
                type="button"
                className="round"
                aria-label={`Next: ${next.detail ?? next.title}`}
                title={preview ? undefined : `Next: ${next.detail ?? next.title} (N)`}
                onClick={player.next}
              >
                <SkipForward aria-hidden="true" />
              </button>
              {preview && (
                <span className="next-card" aria-hidden="true">
                  <img src={stillUrl(preview)} alt="" />
                  <small>Next episode</small>
                  <strong>{next.detail}</strong>
                </span>
              )}
            </span>
          )}
          {full && item.showId !== undefined && (
            <button
              type="button"
              className="round"
              aria-label="Episodes"
              aria-expanded={panel === "episodes"}
              title="Episodes (E)"
              onClick={() => flip("episodes")}
            >
              <ListVideo aria-hidden="true" />
            </button>
          )}
          {full && (
            <div className="volume">
              <button
                type="button"
                className="round"
                aria-label={silent ? "Turn the sound on" : "Mute"}
                title={silent ? "Sound on (M)" : "Mute (M)"}
                onClick={() =>
                  changeSound(sound.volume === 0 ? { volume: 0.5, muted: false } : { muted: !sound.muted })
                }
              >
                <VolumeIcon aria-hidden="true" />
              </button>
              <input
                type="range"
                className="slider"
                aria-label="Volume"
                min={0}
                max={1}
                step={0.05}
                value={sound.muted ? 0 : sound.volume}
                style={{ "--played": `${(sound.muted ? 0 : sound.volume) * 100}%` } as React.CSSProperties}
                onChange={(e) => changeSound({ volume: Number(e.currentTarget.value), muted: false })}
              />
            </div>
          )}
          {full && (
            <span className="clock">
              {clock(seekTarget ?? time)} <span>/ {clock(duration)}</span>
            </span>
          )}
          <span className="spacer" />
          {full && media.audio.length > 1 && (
            <label className="pill pill-select" title="Audio track">
              <AudioLines aria-hidden="true" />
              <select
                aria-label="Audio track"
                value={audio}
                onChange={(e) => {
                  setKeepFailed(false);
                  setAudio(Number(e.currentTarget.value));
                }}
              >
                {media.audio.map((track) => (
                  <option key={track.n} value={track.n}>
                    {trackLabel(track)}
                  </option>
                ))}
              </select>
              <ChevronDown aria-hidden="true" className="chevron" />
            </label>
          )}
          {full && (
            <>
              <div className="speed-picker">
                <button
                  type="button"
                  ref={speedButton}
                  className="pill"
                  aria-label="Speed"
                  title="Speed"
                  aria-expanded={panel === "speed"}
                  onClick={() => flip("speed")}
                >
                  <Gauge aria-hidden="true" />
                  {speed}×
                  <ChevronDown aria-hidden="true" className="chevron" />
                </button>
                {panel === "speed" && (
                  <fieldset className="speed-options" aria-label="Playback speed">
                    {SPEEDS.map((value) => (
                      <button
                        key={value}
                        type="button"
                        aria-pressed={value === speed}
                        onClick={() => {
                          setSpeed(value);
                          setPanel(null);
                          speedButton.current?.focus();
                        }}
                      >
                        {value}×
                      </button>
                    ))}
                  </fieldset>
                )}
              </div>
              <button
                type="button"
                className={`pill${subtitleLabel ? " pill-on" : ""}`}
                aria-expanded={panel === "subtitles"}
                title="Subtitles (S)"
                onClick={() => flip("subtitles")}
              >
                <Captions aria-hidden="true" />
                {subtitleLabel || "Subtitles"}
              </button>
              <button
                type="button"
                className="round"
                aria-label="Picture-in-picture"
                title="Picture-in-picture (P)"
                onClick={() => player.setMode("pip")}
              >
                <PictureInPicture2 aria-hidden="true" />
              </button>
              <button
                type="button"
                className="round"
                aria-label={fullscreen ? "Leave full screen" : "Full screen"}
                title={fullscreen ? "Leave full screen (F)" : "Full screen (F)"}
                onClick={toggleFullscreen}
              >
                {fullscreen ? <Minimize aria-hidden="true" /> : <Maximize aria-hidden="true" />}
              </button>
            </>
          )}
        </div>
      </footer>

      {full && panel === "episodes" && item.showId !== undefined && (
        <EpisodePanel showId={item.showId} videoId={videoId} onClose={() => setPanel(null)} />
      )}
      {full && panel === "subtitles" && (
        <SubtitlePanel
          tracks={media.subtitles}
          prefs={shown}
          offset={offset}
          onPrefs={updatePrefs}
          onOffset={updateOffset}
          onClose={() => setPanel(null)}
        />
      )}
    </div>
  );
}
