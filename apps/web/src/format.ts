import type { MovieCard, Progress } from "./api";

/** Where someone stands with a film, an episode, a season or a show. `left` counts episodes. */
export interface Seen {
  fraction: number;
  done: boolean;
  left?: number;
}

/** Leave room for closing credits on short episodes, as on the server. */
export const episodeSeen = (progress: Progress | null) => seenOf(progress, 0.9);

export function seenOf(progress: Progress | null, threshold = 0.95): Seen | null {
  if (!progress || progress.duration <= 0) return null;
  const fraction = Math.min(1, progress.position / progress.duration);
  return fraction > 0.01 ? { fraction, done: fraction >= threshold } : null;
}

/** For several episodes: a season, or a whole show. */
export function seenOfMany(watched: number, total: number, started: boolean): Seen | null {
  if (total > 0 && watched >= total) return { fraction: 1, done: true };
  return watched > 0 || started ? { fraction: watched / Math.max(1, total), done: false, left: total - watched } : null;
}

/** 132 → "2 h 12" */
export function runtime(minutes: number | null): string | null {
  if (!minutes) return null;
  const h = Math.floor(minutes / 60);
  const m = String(minutes % 60).padStart(2, "0");
  return h ? `${h} h ${m}` : `${minutes} min`;
}

/** 2832 → "47:12", 5108 → "1:25:08" */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const pad = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  return h ? `${h}:${pad(Math.floor((s % 3600) / 60))}:${pad(s % 60)}` : `${Math.floor(s / 60)}:${pad(s % 60)}`;
}

/** When a film or episode would be over if it started now, from what is left of it: "ends 23:12". */
export function endsAt(minutes: number | null, left?: { position: number; duration: number } | null): string | null {
  const seconds = left ? left.duration - left.position : (minutes ?? 0) * 60;
  if (seconds <= 0) return null;
  const end = new Date(Date.now() + seconds * 1000);
  return `ends ${end.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
}

export function timeLeft(p: { position: number; duration: number }): string {
  return `${runtime(Math.max(1, Math.round((p.duration - p.position) / 60)))} left`;
}

export function quality(movie: MovieCard): string | null {
  const height = Number(movie.resolution?.split("x")[1]);
  const width = Number(movie.resolution?.split("x")[0]);
  if (!width) return null;
  // Cropped films (2.39:1) keep their width, so judge by either side.
  if (width >= 3800 || height >= 2000) return "4K";
  if (width >= 1900 || height >= 1000) return "1080p";
  if (width >= 1200 || height >= 700) return "720p";
  return "SD";
}

export function audio(movie: MovieCard): string | null {
  if (!movie.audioCodec) return null;
  const layout = { 1: "mono", 2: "stereo", 6: "5.1", 8: "7.1" }[Math.round(movie.audioChannels ?? 0)];
  return layout ? `${movie.audioCodec} ${layout}` : movie.audioCodec;
}

const TWO_LETTER: Record<string, string> = {
  fre: "fr",
  fra: "fr",
  eng: "en",
  kor: "ko",
  ita: "it",
  spa: "es",
  ger: "de",
  deu: "de",
  jpn: "ja",
  chi: "zh",
  zho: "zh",
  por: "pt",
};

/** "fre" → "fr"; unknown or undetermined → null */
export function langCode(raw: string | null): string | null {
  if (!raw || raw === "und") return null;
  const code = raw.toLowerCase();
  return TWO_LETTER[code] ?? code;
}

/** "fr" → "Français", each language named in itself. */
export function langName(raw: string | null): string {
  const code = langCode(raw);
  if (!code) return "Unknown";
  try {
    const name = new Intl.DisplayNames([code], { type: "language" }).of(code) ?? code;
    return name.charAt(0).toUpperCase() + name.slice(1);
  } catch {
    return code;
  }
}

/** "S01 E02 · Its title" */
export function episodeLabel(episode: { season: number; number: number; title: string | null }): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  const code = `S${pad(episode.season)} E${pad(episode.number)}`;
  return episode.title ? `${code} · ${episode.title}` : code;
}
