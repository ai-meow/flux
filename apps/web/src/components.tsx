import { useQueryClient } from "@tanstack/react-query";
import { ChevronLeft } from "lucide-react";
import { Link, useLocation, useNavigate } from "react-router";
import { imageUrl, type MovieCard, movieQuery, type Show, type ShowCard, showQuery, type WatchItem } from "./api";
import { episodeLabel, runtime, timeLeft } from "./format";
import { type Playable, usePlayer } from "./player/context";

const detailOf = (parts: (string | number | null | undefined | false)[]) => parts.filter(Boolean).join(" · ");

export function MoviePoster({ movie }: { movie: MovieCard }) {
  const queryClient = useQueryClient();
  // Fetch the page as soon as the pointer or focus reaches the poster: by the click, it is there.
  const warm = () => void queryClient.prefetchQuery(movieQuery(movie.id));
  return (
    <Link to={`/movies/${movie.id}`} className="poster" viewTransition onPointerEnter={warm} onFocus={warm}>
      <span className="poster-art">
        <img src={imageUrl("movie", movie.id, "poster")} alt="" loading="lazy" decoding="async" />
      </span>
      <strong>{movie.title}</strong>
      <span>{detailOf([movie.year, runtime(movie.runtime), movie.ratings.imdb?.toFixed(1)])}</span>
    </Link>
  );
}

export function ShowPoster({ show }: { show: ShowCard }) {
  const queryClient = useQueryClient();
  const warm = () => void queryClient.prefetchQuery(showQuery(show.id));
  return (
    <Link to={`/shows/${show.id}`} className="poster" viewTransition onPointerEnter={warm} onFocus={warm}>
      <span className="poster-art">
        <img src={imageUrl("show", show.id, "poster")} alt="" loading="lazy" decoding="async" />
      </span>
      <strong>{show.title}</strong>
      <span>{detailOf([show.year, seasonCount(show.seasons), show.rating?.toFixed(1)])}</span>
    </Link>
  );
}

export const seasonCount = (n: number) => (n === 1 ? "1 season" : `${n} seasons`);

export function MovieGrid({ movies }: { movies: MovieCard[] }) {
  return (
    <div className="grid">
      {movies.map((movie) => (
        <MoviePoster key={movie.id} movie={movie} />
      ))}
    </div>
  );
}

export function ShowGrid({ shows }: { shows: ShowCard[] }) {
  return (
    <div className="grid">
      {shows.map((show) => (
        <ShowPoster key={show.id} show={show} />
      ))}
    </div>
  );
}

/** The episodes of a show from `episodeId` on, so the next one follows by itself. */
export function episodeQueue(show: Show, episodeId: number): Playable[] {
  const from = Math.max(
    0,
    show.episodes.findIndex((e) => e.id === episodeId),
  );
  return show.episodes.slice(from).map((e) => ({ videoId: e.videoId, title: show.title, detail: episodeLabel(e) }));
}

/** Plays what a home card stands for: the film, or the episode and those after it. */
export function usePlayItem() {
  const player = usePlayer();
  const queryClient = useQueryClient();
  return async (item: WatchItem) => {
    if (item.kind === "movie") return player.play([{ videoId: item.videoId, title: item.title }]);
    const show = await queryClient.fetchQuery(showQuery(item.id));
    const episode = show.episodes.find((e) => e.videoId === item.videoId);
    player.play(episode ? episodeQueue(show, episode.id) : [item]);
  };
}

export const itemLink = (item: WatchItem) => `/${item.kind === "movie" ? "movies" : "shows"}/${item.id}`;

/** A wide card that resumes a film or a show when clicked. */
export function ResumeCard({ item }: { item: WatchItem }) {
  const play = usePlayItem();
  return (
    <button type="button" className="resume" onClick={() => void play(item)}>
      <span className="resume-art">
        <img src={item.image} alt="" loading="lazy" />
        <strong>{item.title}</strong>
      </span>
      {item.progress && <Bar value={item.progress.position / item.progress.duration} />}
      <span className="resume-meta">
        <span>{item.detail}</span>
        {item.progress && <span>{timeLeft(item.progress)}</span>}
      </span>
    </button>
  );
}

/**
 * Leads back to where the visitor came from. On a page opened directly
 * (a bookmark, a shared link) there is nowhere to go back to: it leads up to `to`.
 */
export function Back({ to, label }: { to: string; label: string }) {
  const navigate = useNavigate();
  const cameFromApp = useLocation().key !== "default";
  return (
    <Link
      to={to}
      className="back"
      onClick={(e) => {
        if (!cameFromApp) return;
        e.preventDefault();
        navigate(-1);
      }}
    >
      <ChevronLeft aria-hidden="true" />
      {cameFromApp ? "Back" : label}
    </Link>
  );
}

export function Bar({ value }: { value: number }) {
  return (
    <span className="bar" aria-hidden="true">
      <span style={{ width: `${Math.min(100, Math.max(0, value * 100))}%` }} />
    </span>
  );
}

/** The title's own artwork when there is one, plain text otherwise. */
export function Title({ owner, of }: { owner: "movie" | "show"; of: { id: number; title: string; hasLogo: boolean } }) {
  return (
    <h1>
      {of.hasLogo ? <img className="title-logo" src={imageUrl(owner, of.id, "logo")} alt={of.title} /> : of.title}
    </h1>
  );
}
