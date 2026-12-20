import type { QueryClient } from "@tanstack/react-query";
import { movieQuery, showQuery } from "../api";
import { episodeQueue } from "../components";
import type { Playable } from "./context";

export function watchKey(item: Playable) {
  return item.showId !== undefined ? `episode-${item.showId}-${item.episodeId}` : `movie-${item.movieId}`;
}

/** Resolve a shared or reloaded link against the signed-in viewer's library. */
export async function watchQueue(client: QueryClient, key: string): Promise<Playable[]> {
  const film = /^movie-(\d+)$/.exec(key);
  if (film) {
    const movie = await client.fetchQuery(movieQuery(Number(film[1])));
    return [{ movieId: movie.id, videoId: movie.videoId, title: movie.title }];
  }
  const match = /^episode-(\d+)-(\d+)$/.exec(key);
  if (!match) return [];
  const show = await client.fetchQuery(showQuery(Number(match[1])));
  const episode = show.episodes.find((e) => e.id === Number(match[2]));
  return episode ? episodeQueue(show, episode.id) : [];
}
