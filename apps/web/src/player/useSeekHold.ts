import { type MouseEvent, type PointerEvent, type RefObject, useCallback, useEffect, useRef, useState } from "react";

type Source = "ArrowLeft" | "ArrowRight" | number;

/** Accumulate jumps independently of OS key repeat. Only the release seeks the stream. */
export function useSeekHold(video: RefObject<HTMLVideoElement | null>, duration: number, seek: (time: number) => void) {
  const [target, setTarget] = useState<number | null>(null);
  const active = useRef<{ source: Source; time: number; timer: number; resume: boolean } | null>(null);

  const finish = useCallback(
    (source?: Source, cancel = false) => {
      const hold = active.current;
      if (!hold || (source !== undefined && hold.source !== source)) return;
      clearTimeout(hold.timer);
      active.current = null;
      setTarget(null);
      if (!cancel) seek(hold.time);
      if (hold.resume) void video.current?.play().catch(() => {});
    },
    [seek, video],
  );

  const start = useCallback(
    (source: Source, step: number) => {
      const v = video.current;
      if (!v || active.current) return;
      const advance = (time: number) => Math.max(0, Math.min(duration - 2, time + step));
      const hold = { source, time: advance(v.currentTime), timer: 0, resume: false };
      active.current = hold;
      const repeat = () => {
        const next = advance(hold.time);
        if (!v.paused) {
          hold.resume = true;
          v.pause();
        }
        setTarget(next);
        if (next === hold.time) return;
        hold.time = next;
        hold.timer = window.setTimeout(repeat, 250);
      };
      hold.timer = window.setTimeout(repeat, 400);
    },
    [duration, video],
  );

  useEffect(() => {
    const stop = () => finish();
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("blur", stop);
      if (active.current) clearTimeout(active.current.timer);
      active.current = null;
    };
  }, [finish]);

  const button = (step: number) => ({
    onPointerDown(e: PointerEvent<HTMLButtonElement>) {
      if (!e.isPrimary || e.button !== 0) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      start(e.pointerId, step);
    },
    onPointerUp: (e: PointerEvent) => finish(e.pointerId),
    onPointerCancel: (e: PointerEvent) => finish(e.pointerId, true),
    onLostPointerCapture: (e: PointerEvent) => finish(e.pointerId, true),
    onClick(e: MouseEvent) {
      // Keyboard and assistive activation have no preceding pointer events.
      if (e.detail === 0 && video.current) seek(video.current.currentTime + step);
    },
  });
  return { target, start, finish, button };
}
