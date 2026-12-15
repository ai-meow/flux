import type { Cue, SubtitleTrack } from "../api";
import { langCode } from "../format";

/** Text of every cue on screen at `t`. Cues are sorted by start time. */
export function textAt(cues: Cue[] | undefined, t: number): string {
  if (!cues?.length) return "";
  let lo = 0;
  let hi = cues.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if ((cues[mid] as Cue).s <= t) lo = mid + 1;
    else hi = mid;
  }
  // `lo` is the first cue starting after t; overlapping cues sit just before it.
  const active: string[] = [];
  for (let i = lo - 1; i >= Math.max(0, lo - 4); i--) {
    const cue = cues[i] as Cue;
    if (cue.e > t) active.unshift(cue.t);
  }
  return active.join("\n");
}

export type SubtitleSize = "S" | "M" | "L";

export interface SubtitlePrefs {
  /** Preferred languages, so a choice carries over to the next film. */
  main: string | null;
  second: string | null;
  size: SubtitleSize;
}

const PREFS_KEY = "flux.subtitles";
const DEFAULTS: SubtitlePrefs = { main: null, second: null, size: "M" };

export function loadPrefs(): SubtitlePrefs {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(PREFS_KEY) ?? "{}") };
  } catch {
    return DEFAULTS;
  }
}

export function savePrefs(prefs: SubtitlePrefs) {
  localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
}

/** Timing correction is a property of one film's files, so it is kept per film. */
export function loadOffset(movieId: number): number {
  return Number(localStorage.getItem(`flux.offset.${movieId}`)) || 0;
}

export function saveOffset(movieId: number, offset: number) {
  if (offset) localStorage.setItem(`flux.offset.${movieId}`, String(offset));
  else localStorage.removeItem(`flux.offset.${movieId}`);
}

export function trackFor(tracks: SubtitleTrack[], lang: string | null): string | null {
  if (!lang) return null;
  return tracks.find((t) => t.text && langCode(t.lang) === lang)?.id ?? null;
}
