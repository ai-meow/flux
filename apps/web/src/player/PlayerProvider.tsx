import { lazy, type ReactNode, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { type Playable, type PlayerApi, PlayerContext, type PlayerMode } from "./context";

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
 * The player lives above the router, in an element of its own, so the video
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
    document.body.append(host);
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

  const api = useMemo<PlayerApi>(
    () => ({
      play: (queue, index = 0) => {
        setPlaying({ queue, index });
        setMode("full");
      },
      next: () =>
        setPlaying((now) => (now && now.index + 1 < now.queue.length ? { ...now, index: now.index + 1 } : now)),
      setMode,
      close: () => {
        pipWindow.current?.close();
        dock();
        setPlaying(null);
      },
    }),
    [setMode, dock],
  );

  useEffect(() => {
    host.className = `player player-${mode}`;
  }, [host, mode]);

  // The element stays where it is from one episode to the next: taking it out would end full screen.
  useEffect(() => {
    if (!playing) host.remove();
    else if (!host.isConnected) document.body.append(host);
  }, [host, playing]);
  useEffect(() => () => host.remove(), [host]);

  const item = playing?.queue[playing.index];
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
