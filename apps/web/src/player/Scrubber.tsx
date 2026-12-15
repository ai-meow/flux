import { useEffect, useState } from "react";
import { clock } from "../format";

interface Props {
  videoId: number;
  time: number;
  duration: number;
  /** Seek while dragging. Off when each seek costs a new stream: then only the release seeks. */
  live: boolean;
  /** Show a still from the film above the pointer. */
  preview: boolean;
  onSeek: (time: number) => void;
}

/** Must match the server's step between stills. */
const STILL_STEP = 10;

/** The time bar: drag or click to seek, hover to see what is there. */
export function Scrubber({ videoId, time, duration, live, preview, onSeek }: Props) {
  // Where the thumb is held during a drag that has not seeked yet.
  const [held, setHeld] = useState<number | null>(null);
  const [hover, setHover] = useState<{ time: number; ratio: number } | null>(null);
  const [still, setStill] = useState<number | null>(null);
  const shown = held ?? time;

  const release = () => {
    if (held === null) return;
    onSeek(held);
    setHeld(null);
  };

  // A still is asked for once the pointer rests, not for every pixel it crosses.
  const bucket = hover && preview ? Math.floor(hover.time / STILL_STEP) * STILL_STEP : null;
  useEffect(() => {
    if (bucket === null) return setStill(null);
    const timer = setTimeout(() => setStill(bucket), 120);
    return () => clearTimeout(timer);
  }, [bucket]);

  return (
    <div
      className="scrub"
      onPointerMove={(e) => {
        const box = e.currentTarget.getBoundingClientRect();
        const ratio = Math.min(1, Math.max(0, (e.clientX - box.left) / box.width));
        setHover({ time: ratio * duration, ratio });
      }}
      onPointerLeave={() => setHover(null)}
    >
      {hover && (
        <div className="scrub-preview" style={{ "--at": hover.ratio } as React.CSSProperties}>
          {still !== null && <img src={`/api/videos/${videoId}/still?t=${still}`} alt="" />}
          <span>{clock(hover.time)}</span>
        </div>
      )}
      <input
        type="range"
        className="slider"
        aria-label="Position"
        aria-valuetext={`${clock(shown)} of ${clock(duration)}`}
        min={0}
        max={duration}
        step={1}
        value={shown}
        style={{ "--played": `${(shown / duration) * 100}%` } as React.CSSProperties}
        onChange={(e) => {
          const to = Number(e.currentTarget.value);
          if (live) onSeek(to);
          else setHeld(to);
        }}
        onPointerUp={release}
        onKeyUp={release}
        onBlur={release}
      />
    </div>
  );
}
