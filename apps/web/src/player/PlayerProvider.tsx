import { useQueryClient } from "@tanstack/react-query";
import {
  lazy,
  type ReactNode,
  Suspense,
  useCallback,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import { useLocation, useNavigate } from "react-router";
import { type Playable, type PlayerApi, PlayerContext, type PlayerMode } from "./context";
import { watchKey, watchQueue } from "./watch";

// The player is the heaviest part of the app and is not needed to browse.
const Player = lazy(() => import("./Player"));

interface DocumentPictureInPicture {
  requestWindow(options: { width: number; height: number }): Promise<Window>;
}

const documentPip = (window as { documentPictureInPicture?: DocumentPictureInPicture }).documentPictureInPicture;

/** Opens a picture-in-picture window that carries the page's styles. */
async function openPipWindow(): Promise<Window | null> {
  if (!documentPip) return null;
  const pip = await documentPip.requestWindow({ width: 480, height: 270 });
  for (const sheet of document.styleSheets) {
    try {
      const style = pip.document.createElement("style");
      style.textContent = Array.from(sheet.cssRules, (rule) => rule.cssText).join("\n");
      pip.document.head.append(style);
    } catch {
      // Cross-origin sheets cannot be read, only linked.
      if (!sheet.href) continue;
      const link = pip.document.createElement("link");
      link.rel = "stylesheet";
      link.href = sheet.href;
      pip.document.head.append(link);
    }
  }
  return pip;
}

/**
 * The player lives above the pages, in an element of its own, so the video
 * keeps playing while the pages under it change, and the whole player
 * (subtitles and controls included) can move into a picture-in-picture window.
 */
export function PlayerProvider({ children }: { children: ReactNode }) {
  const [playing, setPlaying] = useState<{ queue: Playable[]; index: number } | null>(null);
  const [mode, setModeState] = useState<PlayerMode>("full");
  const host = useMemo(() => document.createElement("div"), []);
  const pipWindow = useRef<Window | null>(null);

  const dock = useCallback(() => {
    pipWindow.current = null;
    if (host.parentElement !== document.body) document.body.append(host);
  }, [host]);

  const setMode = useCallback(
    (next: PlayerMode) => {
      // Full screen belongs to the full player only.
      if (next !== "full" && document.fullscreenElement) void document.exitFullscreen();
      if (next !== "pip") {
        pipWindow.current?.close();
        dock();
        setModeState(next);
        return;
      }
      // Must run inside the click that asked for it; falls back to the docked player.
      setModeState("mini");
      void openPipWindow().then((pip) => {
        if (!pip) return setModeState("mini");
        pipWindow.current = pip;
        pip.document.body.append(host);
        pip.addEventListener("pagehide", () => {
          if (pipWindow.current !== pip) return;
          dock();
          setModeState("mini");
        });
        setModeState("pip");
      });
    },
    [host, dock],
  );

  const item = playing?.queue[playing.index];
  const client = useQueryClient();
  const location = useLocation();
  const navigate = useNavigate();
  const watch = new URLSearchParams(location.search).get("watch");

  // One history entry for the full player, even across a whole season.
  const link = useCallback(
    (target: Playable | null) => {
      const params = new URLSearchParams(location.search);
      if (target) params.set("watch", watchKey(target));
      else if (!params.has("watch")) return;
      else if (location.state?.fromPlayerPage) return void navigate(-1);
      else params.delete("watch");
      void navigate(
        { pathname: location.pathname, search: params.toString(), hash: location.hash },
        {
          replace: watch !== null,
          state: watch === null ? { fromPlayerPage: true } : location.state,
        },
      );
    },
    [location, navigate, watch],
  );

  const api = useMemo<PlayerApi>(
    () => ({
      play: (queue, index = 0) => {
        const selected = queue[index];
        if (!selected) return;
        setPlaying({ queue, index });
        setMode("full");
        link(selected);
      },
      next: () => {
        if (!playing) return;
        const index = playing.index + 1;
        const next = playing.queue[index];
        if (!next) return;
        setPlaying({ ...playing, index });
        if (mode === "full") link(next);
      },
      setMode: (next) => {
        setMode(next);
        link(next === "full" && item ? item : null);
      },
      close: () => {
        pipWindow.current?.close();
        dock();
        setPlaying(null);
        link(null);
      },
    }),
    [setMode, dock, link, playing, item, mode],
  );

  // Only navigation restores a queue. Ordinary playback updates must not restart it.
  const restore = useEffectEvent((key: string | null) => {
    if (key === null) {
      if (mode === "full") setPlaying(null);
      return;
    }
    if (item && watchKey(item) === key) {
      if (mode !== "full") setMode("full");
      return;
    }
    let cancelled = false;
    void watchQueue(client, key).then(
      (queue) => {
        if (cancelled) return;
        if (!queue.length) return link(null);
        setPlaying({ queue, index: 0 });
        setMode("full");
      },
      () => {
        if (!cancelled) link(null);
      },
    );
    return () => {
      cancelled = true;
    };
  });
  useEffect(() => restore(watch), [watch]);

  useEffect(() => {
    host.className = `player player-${mode}`;
  }, [host, mode]);

  // The element stays where it is from one episode to the next: taking it out would end full screen.
  useEffect(() => {
    if (!playing) host.remove();
    else if (!host.isConnected) document.body.append(host);
  }, [host, playing]);
  useEffect(() => () => host.remove(), [host]);

  return (
    <PlayerContext value={api}>
      {children}
      {item &&
        createPortal(
          <Suspense fallback={<p className="player-message">Opening…</p>}>
            <Player key={item.videoId} item={item} next={playing?.queue[playing.index + 1]} mode={mode} />
          </Suspense>,
          host,
        )}
    </PlayerContext>
  );
}
