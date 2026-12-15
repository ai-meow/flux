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
}

/** How a film's file can be played. Slow the first time: the server has to inspect the file. */
export interface Media {
  playback: { mode: "direct" | "remux"; reason: string | null; duration: number };
  audio: AudioTrack[];
  subtitles: SubtitleTrack[];
}

export interface SubtitlePrefs {
  /** Preferred languages, so a choice carries over to the next film and the next device. */
  main: string | null;
  second: string | null;
  size: "S" | "M" | "L";
}

export interface User {
  id: number;
  name: string;
  admin: boolean;
  prefs: { subtitles?: SubtitlePrefs };
}

export interface Account {
  id: number;
  name: string;
  admin: boolean;
  disabled: boolean;
  createdAt: string;
}

export interface ServerSettings {
  radarrUrl: string;
  radarrKeySet: boolean;
  tmdbKeySet: boolean;
  pathFrom: string;
  pathTo: string;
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

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

async function request<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const res = await fetch(`/api${path}`, {
    method,
    headers: body === undefined ? undefined : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  // Errors carry a short sentence meant to be shown as it is.
  if (!res.ok) throw new ApiError(res.status, await res.text());
  const text = await res.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

const get = <T>(path: string) => request<T>(path);

export const authQuery = queryOptions({
  queryKey: ["auth"],
  queryFn: () => get<{ needsSetup: boolean; user: User | null }>("/auth/state"),
  staleTime: Number.POSITIVE_INFINITY,
});

export const auth = {
  signIn: (name: string, password: string) => request<void>("/auth/login", "POST", { name, password }),
  setUp: (name: string, password: string) => request<void>("/auth/setup", "POST", { name, password }),
  signOut: () => request<void>("/auth/logout", "POST"),
  savePrefs: (prefs: User["prefs"]) => request<void>("/me/prefs", "PUT", prefs),
  changePassword: (current: string, next: string) => request<void>("/me/password", "PUT", { current, new: next }),
};

export const accountsQuery = queryOptions({
  queryKey: ["admin", "users"],
  queryFn: () => get<Account[]>("/admin/users"),
});

export const serverSettingsQuery = queryOptions({
  queryKey: ["admin", "settings"],
  queryFn: () => get<ServerSettings>("/admin/settings"),
});

export const admin = {
  createAccount: (account: { name: string; password: string; admin: boolean }) =>
    request<void>("/admin/users", "POST", account),
  updateAccount: (id: number, change: { password?: string; admin?: boolean; disabled?: boolean }) =>
    request<void>(`/admin/users/${id}`, "PATCH", change),
  deleteAccount: (id: number) => request<void>(`/admin/users/${id}`, "DELETE"),
  /** Keys left out stay as they are; an empty string removes one. */
  saveSettings: (
    settings: Omit<ServerSettings, "radarrKeySet" | "tmdbKeySet"> & { radarrKey?: string; tmdbKey?: string },
  ) => request<void>("/admin/settings", "PUT", settings),
  sync: () => request<void>("/admin/sync", "POST"),
};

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

export const mediaQuery = (id: number) =>
  queryOptions({ queryKey: ["media", id], queryFn: () => get<Media>(`/movies/${id}/media`), staleTime: 300_000 });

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
