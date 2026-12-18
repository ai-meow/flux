import { queryOptions } from "@tanstack/react-query";

export interface Progress {
  position: number;
  duration: number;
}

export interface MovieCard {
  id: number;
  /** The file to play. */
  videoId: number;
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
  liked: boolean;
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
  /** The language heard, as two letters: the film's own when the track does not say. */
  spoken: string | null;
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

export interface ShowCard {
  id: number;
  title: string;
  year: number | null;
  genres: string[];
  /** Out of 10. */
  rating: number | null;
  network: string | null;
  ended: boolean;
  seasons: number;
  episodes: number;
  hasLogo: boolean;
  /** Episodes this user has seen to the end, and whether any was ever played. */
  watched: number;
  started: boolean;
  liked: boolean;
}

export interface Episode {
  id: number;
  videoId: number;
  season: number;
  number: number;
  title: string | null;
  overview: string | null;
  airDate: string | null;
  runtime: number | null;
  progress: Progress | null;
}

export interface Show extends Omit<ShowCard, "episodes"> {
  overview: string | null;
  certification: string | null;
  runtime: number | null;
  imdbId: string | null;
  /** Only the episodes that have a file. */
  episodes: Episode[];
  /** Id of the episode to offer: the one in progress, or the one after the last watched. */
  upNext: number | null;
}

/** Something to resume on the home page: a film, or the next episode of a show. */
export interface WatchItem {
  kind: "movie" | "episode";
  /** The film's id, or the show's. */
  id: number;
  videoId: number;
  title: string;
  hasLogo: boolean;
  detail: string;
  image: string;
  progress: Progress | null;
}

/** How a file can be played. Slow the first time: the server has to inspect the file. */
export interface Media {
  playback: { mode: "direct" | "remux"; reason: string | null; duration: number };
  audio: AudioTrack[];
  /** The track in the film's own language, the first one when none says it is. */
  audioDefault: number;
  subtitles: SubtitleTrack[];
  /** Stretches the file itself marks as recap, intro or credits. */
  skips: { kind: "recap" | "intro" | "credits"; start: number; end: number }[];
  /** Where this user left off, 0 when starting over. */
  resumeAt: number;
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
  sonarrUrl: string;
  sonarrKeySet: boolean;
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
  title: string | null;
  percent: number;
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
  /** Lets in the device that shows this code, signed in as the current user. */
  connectDevice: (code: string) => request<void>("/me/devices", "POST", { code }),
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
    settings: Omit<ServerSettings, "radarrKeySet" | "sonarrKeySet" | "tmdbKeySet"> & {
      radarrKey?: string;
      sonarrKey?: string;
      tmdbKey?: string;
    },
  ) => request<void>("/admin/settings", "PUT", settings),
  sync: () => request<void>("/admin/sync", "POST"),
};

/** One row of the home page, as the server composed it from the library. */
export type HomeRow = { id: string; title: string } & (
  | { kind: "movies"; items: MovieCard[] }
  | { kind: "shows"; items: ShowCard[] }
);

export const homeQuery = queryOptions({
  queryKey: ["home"],
  queryFn: () => get<{ continue: WatchItem[]; rows: HomeRow[] }>("/home"),
});

/** What a viewer says about a film or show without playing it. */
export const marks = {
  like: (owner: "movie" | "show", id: number, liked: boolean) =>
    request<void>(`/${owner}s/${id}/like`, "PUT", { liked }),
  watchVideo: (videoId: number, watched: boolean) => request<void>(`/videos/${videoId}/watched`, "PUT", { watched }),
  /** A whole show, or one of its seasons. */
  watchShow: (id: number, season: number | null, watched: boolean) =>
    request<void>(`/shows/${id}/watched`, "PUT", { watched, season }),
};

export const moviesQuery = (q: string) =>
  queryOptions({
    queryKey: ["movies", q],
    queryFn: () => get<MovieCard[]>(`/movies?q=${encodeURIComponent(q)}`),
  });

/** Names from the library that finish what is typed in the search box. */
export const suggestQuery = (q: string) =>
  queryOptions({
    queryKey: ["suggest", q],
    queryFn: () => get<string[]>(`/suggest?q=${encodeURIComponent(q)}`),
    enabled: q.trim().length >= 2,
    staleTime: 60_000,
  });

export const movieQuery = (id: number) =>
  queryOptions({ queryKey: ["movie", id], queryFn: () => get<Movie>(`/movies/${id}`) });

export const showsQuery = (q: string) =>
  queryOptions({
    queryKey: ["shows", q],
    queryFn: () => get<ShowCard[]>(`/shows?q=${encodeURIComponent(q)}`),
  });

export const showQuery = (id: number) =>
  queryOptions({ queryKey: ["show", id], queryFn: () => get<Show>(`/shows/${id}`) });

export const mediaQuery = (videoId: number) =>
  queryOptions({
    queryKey: ["media", videoId],
    queryFn: () => get<Media>(`/videos/${videoId}/media`),
    staleTime: 300_000,
  });

export const cuesQuery = (videoId: number, track: string | null) =>
  queryOptions({
    queryKey: ["cues", videoId, track],
    queryFn: () => get<Cue[]>(`/videos/${videoId}/subtitles/${track}`),
    enabled: track !== null,
    staleTime: Number.POSITIVE_INFINITY,
  });

export const arrivingQuery = queryOptions({
  queryKey: ["arriving"],
  queryFn: () => get<Arriving[]>("/arriving"),
  refetchInterval: 30_000,
});

export type Artwork = "poster" | "backdrop" | "logo";

export const imageUrl = (owner: "movie" | "show", id: number, kind: Artwork) => `/api/images/${owner}/${id}/${kind}`;

export const stillUrl = (episodeId: number) => `/api/images/episode/${episodeId}/still`;

export const personImageUrl = (id: number) => `/api/images/person/${id}/photo`;

export function saveProgress(videoId: number, progress: Progress) {
  // keepalive lets the last save finish while the page is closing.
  void fetch(`/api/videos/${videoId}/progress`, {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(progress),
    keepalive: true,
  });
}
