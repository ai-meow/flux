import { createContext, use } from "react";

/** full: covers the page. mini: docked in a corner. pip: in its own always-on-top window. */
export type PlayerMode = "full" | "mini" | "pip";

/** One file to play, and what to call it on screen. */
export type Playable = {
  videoId: number;
  title: string;
} & (
  | { movieId: number; showId?: never; episodeId?: never; detail?: never }
  | { movieId?: never; showId: number; episodeId: number; detail: string }
);

export interface PlayerApi {
  /** Plays `queue[index]`, then what follows it. */
  play: (queue: Playable[], index?: number) => void;
  /** Moves on to the next in the queue, if there is one. */
  next: () => void;
  setMode: (mode: PlayerMode) => void;
  close: () => void;
}

export const PlayerContext = createContext<PlayerApi | null>(null);

export function usePlayer(): PlayerApi {
  const api = use(PlayerContext);
  if (!api) throw new Error("usePlayer needs a PlayerProvider");
  return api;
}
