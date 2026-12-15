import { createContext, use } from "react";

/** full: covers the page. mini: docked in a corner. pip: in its own always-on-top window. */
export type PlayerMode = "full" | "mini" | "pip";

export interface PlayerApi {
  play: (movieId: number) => void;
  setMode: (mode: PlayerMode) => void;
  close: () => void;
}

export const PlayerContext = createContext<PlayerApi | null>(null);

export function usePlayer(): PlayerApi {
  const api = use(PlayerContext);
  if (!api) throw new Error("usePlayer needs a PlayerProvider");
  return api;
}
