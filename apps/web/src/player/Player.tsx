import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { cuesQuery, type Media, mediaQuery, type SubtitlePrefs, saveProgress } from "../api";
import { clock, langName } from "../format";
import { useSubtitlePrefs } from "../session";
import { type Playable, type PlayerMode, usePlayer } from "./context";
import { SubtitlePanel } from "./SubtitlePanel";
import { loadOffset, saveOffset, textAt, trackFor } from "./subtitles";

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

const SIZE_SCALE = { S: 0.8, M: 1, L: 1.25 } as const;

function Playback({ item, next, media, mode }: Props & { media: Media }) {
  const player = usePlayer();
  const queryClient = useQueryClient();
  const video = useRef<HTMLVideoElement>(null);
  const { videoId } = item;
  const { duration, mode: playMode, reason } = media.playback;
  const remux = playMode === "remux";
  const [resumeAt] = useState(media.resumeAt);
  // A remuxed stream cannot be seeked: each seek asks the server for a new stream
  // starting at `base`, and the video's clock is `base` plus the stream's own clock.
  const [base, setBase] = useState(remux ? resumeAt : 0);
  const [audio, setAudio] = useState(0);
  const [time, setTime] = useState(resumeAt);
  const [paused, setPaused] = useState(false);
  const [idle, setIdle] = useState(false);
  const [panelOpen, setPanelOpen] = useState(false);

  const src = remux ? `/api/videos/${videoId}/remux?t=${base}&a=${audio}` : `/api/videos/${videoId}/stream`;
  const now = useCallback(() => base + (video.current?.currentTime ?? 0), [base]);

  const seek = useCallback(
    (to: number) => {
      const t = Math.min(Math.max(0, to), Math.max(0, duration - 2));
      setTime(t);
      if (remux) setBase(t);
      else if (video.current) video.current.currentTime = t;
    },
    [remux, duration],
  );

  const toggle = useCallback(() => {
    const v = video.current;
    if (v) void (v.paused ? v.play() : v.pause());
  }, []);

  // --- Subtitles -----------------------------------------------------------
  const [prefs, setPrefs] = useSubtitlePrefs();
  const [offset, setOffset] = useState(() => loadOffset(videoId));
  const mainTrack = trackFor(media.subtitles, prefs.main);
  const secondTrack = trackFor(media.subtitles, prefs.second);
  const mainCues = useQuery(cuesQuery(videoId, mainTrack)).data;
  const secondCues = useQuery(cuesQuery(videoId, secondTrack)).data;
  const [lines, setLines] = useState({ main: "", second: "" });

  const updatePrefs = (patch: Partial<SubtitlePrefs>) => setPrefs({ ...prefs, ...patch });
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
  // Kept in a ref so the last position is still known once the video is gone.
  const position = useRef(resumeAt);
  const persist = useCallback(() => {
    if (position.current > 0) saveProgress(videoId, { position: position.current, duration });
  }, [videoId, duration]);

  useEffect(() => {
    const timer = setInterval(() => !video.current?.paused && persist(), 10_000);
    return () => {
      clearInterval(timer);
      persist();
    };
  }, [persist]);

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
  useEffect(() => {
    if (mode !== "full") return;
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.metaKey || e.ctrlKey) return;
      const actions: Record<string, () => void> = {
        " ": toggle,
        k: toggle,
        ArrowLeft: () => seek(now() - 10),
        ArrowRight: () => seek(now() + 10),
        f: () =>
          void (document.fullscreenElement
            ? document.exitFullscreen()
            : video.current?.parentElement?.requestFullscreen()),
        p: () => player.setMode("pip"),
        s: () => setPanelOpen((open) => !open),
        Escape: () => (panelOpen ? setPanelOpen(false) : player.setMode("mini")),
      };
      const action = actions[e.key];
      if (!action) return;
      e.preventDefault();
      action();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [mode, toggle, seek, now, player, panelOpen]);

  const idleTimer = useRef(0);
  const wake = () => {
    setIdle(false);
    clearTimeout(idleTimer.current);
    idleTimer.current = window.setTimeout(() => setIdle(true), 3000);
  };
  useEffect(() => () => clearTimeout(idleTimer.current), []);

  const hidden = idle && !paused && !panelOpen;
  const subtitleLabel = [prefs.main, prefs.second]
    .filter((lang) => trackFor(media.subtitles, lang))
    .map((lang) => lang?.toUpperCase())
    .join(" + ");

  return (
    <div className={`stage${hidden ? " stage-idle" : ""}`} onPointerMove={wake} onPointerDown={wake}>
      {/* biome-ignore lint/a11y/useMediaCaption: subtitles are drawn by the player itself */}
      <video
        ref={video}
        src={src}
        autoPlay
        playsInline
        onClick={toggle}
        onLoadedMetadata={(e) => {
          if (!remux && resumeAt && e.currentTarget.currentTime < 1) e.currentTarget.currentTime = resumeAt;
        }}
        onTimeUpdate={() => {
          position.current = now();
          setTime(position.current);
        }}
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

      <div
        className="subtitles"
        style={{ "--sub-scale": SIZE_SCALE[prefs.size] } as React.CSSProperties}
        aria-live="off"
      >
        {lines.second && <p className="subtitle-second">{lines.second}</p>}
        {lines.main && <p className="subtitle-main">{lines.main}</p>}
      </div>

      <header className="stage-top">
        {mode === "full" && (
          <button
            type="button"
            className="round"
            aria-label="Keep watching in a corner"
            onClick={() => player.setMode("mini")}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M15 5l-7 7 7 7" />
            </svg>
          </button>
        )}
        <div className="stage-title">
          <strong>{item.title}</strong>
          {item.detail && <span>{item.detail}</span>}
          {mode === "full" && <span>{remux ? `Converting sound on the fly (${reason})` : "Direct play"}</span>}
        </div>
        {mode !== "full" && (
          <button
            type="button"
            className="round"
            aria-label="Back to the full player"
            onClick={() => player.setMode("full")}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7" />
            </svg>
          </button>
        )}
        {mode !== "full" && (
          <button type="button" className="round" aria-label="Stop" onClick={player.close}>
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 5l14 14M19 5L5 19" />
            </svg>
          </button>
        )}
      </header>

      <footer className="stage-bottom">
        <div className="scrub">
          <span>{clock(time)}</span>
          <input
            type="range"
            aria-label="Position"
            min={0}
            max={duration}
            step={1}
            value={time}
            style={{ "--played": `${(time / duration) * 100}%` } as React.CSSProperties}
            onChange={(e) => seek(Number(e.currentTarget.value))}
          />
          <span>−{clock(duration - time)}</span>
        </div>
        <div className="controls">
          <button type="button" className="round" aria-label="Back 10 seconds" onClick={() => seek(now() - 10)}>
            −10
          </button>
          <button type="button" className="round round-main" aria-label={paused ? "Play" : "Pause"} onClick={toggle}>
            <svg viewBox="0 0 24 24" aria-hidden="true" className="filled">
              {paused ? <path d="M7 4l13 8-13 8z" /> : <path d="M6 4h4v16H6zM14 4h4v16h-4z" />}
            </svg>
          </button>
          <button type="button" className="round" aria-label="Forward 10 seconds" onClick={() => seek(now() + 10)}>
            +10
          </button>
          {next && (
            <button type="button" className="pill" title={next.detail ?? next.title} onClick={player.next}>
              Next episode
            </button>
          )}
          <span className="spacer" />
          {mode === "full" && remux && media.audio.length > 1 && (
            <select
              className="pill"
              aria-label="Audio track"
              value={audio}
              onChange={(e) => {
                setBase(now());
                setAudio(Number(e.currentTarget.value));
              }}
            >
              {media.audio.map((track) => (
                <option key={track.n} value={track.n}>
                  {track.title ?? langName(track.lang)}
                </option>
              ))}
            </select>
          )}
          {mode === "full" && (
            <>
              <button
                type="button"
                className={`pill${subtitleLabel ? " pill-on" : ""}`}
                aria-expanded={panelOpen}
                onClick={() => setPanelOpen((open) => !open)}
              >
                {subtitleLabel ? `Subtitles ${subtitleLabel}` : "Subtitles"}
              </button>
              <button type="button" className="pill" onClick={() => player.setMode("pip")}>
                Picture-in-picture
              </button>
            </>
          )}
        </div>
      </footer>

      {mode === "full" && panelOpen && (
        <SubtitlePanel
          tracks={media.subtitles}
          prefs={prefs}
          offset={offset}
          onPrefs={updatePrefs}
          onOffset={updateOffset}
          onClose={() => setPanelOpen(false)}
        />
      )}
    </div>
  );
}
