import { queryOptions } from "@tanstack/react-query";

export interface Progress {
  position: number;
  duration: number;
}

export interface MovieCard {
  id: number;
  title: string;
  year: number | null;
  runtime: number | null;
  genres: string[];
  resolution: string | null;
  audioCodec: string | null;
  audioChannels: number | null;
  ratings: Ratings;
  /** The title drawn as an image, as on the poster. */
  hasLogo: boolean;
  progress: Progress | null;
}

/** Only the sources that have a score. IMDb and TMDB are out of 10, the others out of 100. */
export interface Ratings {
  imdb?: number;
  tmdb?: number;
  metacritic?: number;
  rottenTomatoes?: number;
}

export interface Person {
  /** TMDB person id */
  id: number;
  name: string;
  /** Character for cast, job for crew. */
  role: string | null;
  hasImage: boolean;
}

export interface AudioTrack {
  n: number;
  lang: string | null;
  title: string | null;
  codec: string;
  channels: number | null;
}

export interface SubtitleTrack {
  id: string;
  lang: string | null;
  title: string | null;
  format: string;
  external: boolean;
  text: boolean;
}

export interface Movie extends MovieCard {
  overview: string | null;
  originalTitle: string | null;
  originalLanguage: string | null;
  certification: string | null;
  studio: string | null;
  collection: string | null;
  released: string | null;
  /** YouTube video id */
  trailer: string | null;
  imdbId: string | null;
  tmdbId: number | null;
  keywords: string[];
  cast: Person[];
  crew: Person[];
  playback: { mode: "direct" | "remux"; reason: string | null; duration: number };
  audio: AudioTrack[];
  subtitles: SubtitleTrack[];
}

export interface Cue {
  s: number;
  e: number;
  t: string;
}

export interface Arriving {
  id: number;
  title: string | null;
  percent: number;
  timeleft: string | null;
  status: string | null;
}

async function get<T>(path: string): Promise<T> {
  const res = await fetch(`/api${path}`);
  if (!res.ok) throw new Error(`${path}: ${res.status}`);
  return res.json() as Promise<T>;
}

export const homeQuery = queryOptions({
  queryKey: ["home"],
  queryFn: () => get<{ continue: MovieCard[]; recent: MovieCard[] }>("/home"),
});

export const moviesQuery = (q: string) =>
  queryOptions({
    queryKey: ["movies", q],
    queryFn: () => get<MovieCard[]>(`/movies?q=${encodeURIComponent(q)}`),
  });

export const movieQuery = (id: number) =>
  queryOptions({ queryKey: ["movie", id], queryFn: () => get<Movie>(`/movies/${id}`) });

export const cuesQuery = (id: number, track: string | null) =>
  queryOptions({
    queryKey: ["cues", id, track],
    queryFn: () => get<Cue[]>(`/movies/${id}/subtitles/${track}`),
    enabled: track !== null,
    staleTime: Number.POSITIVE_INFINITY,
  });

export const arrivingQuery = queryOptions({
  queryKey: ["arriving"],
  queryFn: () => get<Arriving[]>("/arriving"),
  refetchInterval: 30_000,
});

export const imageUrl = (id: number, kind: "poster" | "backdrop" | "logo") => `/api/movies/${id}/image/${kind}`;

export const personImageUrl = (id: number) => `/api/people/${id}/image`;

export function saveProgress(id: number, progress: Progress) {
  // keepalive lets the last save finish while the page is closing.
  void fetch(`/api/movies/${id}/progress`, {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(progress),
    keepalive: true,
  });
}
