import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Check, ChevronLeft, Heart } from "lucide-react";
import { type MouseEvent, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { imageUrl, type MovieCard, movieQuery, type Show, type ShowCard, showQuery, type WatchItem } from "./api";
import { episodeLabel, runtime, type Seen, seenOf, seenOfMany, timeLeft } from "./format";
import { type Playable, usePlayer } from "./player/context";

const detailOf = (parts: (string | number | null | undefined | false)[]) => parts.filter(Boolean).join(" · ");

/** The poster that was clicked becomes the wide picture of the page it opens, unless such a picture is already on screen. */
const carry = (event: MouseEvent<HTMLElement>) => {
  const art = event.currentTarget.querySelector<HTMLElement>(".poster-art");
  if (art && !document.querySelector(".hero-detail")) art.style.viewTransitionName = "hero";
};

export function MoviePoster({ movie }: { movie: MovieCard }) {
  const queryClient = useQueryClient();
  // Fetch the page as soon as the pointer or focus reaches the poster: by the click, it is there.
  const warm = () => void queryClient.prefetchQuery(movieQuery(movie.id));
  return (
    <Link
      to={`/movies/${movie.id}`}
      className="poster"
      viewTransition
      onClick={carry}
      onPointerEnter={warm}
      onFocus={warm}
    >
      <span className="poster-art">
        <img src={imageUrl("movie", movie.id, "poster")} alt="" loading="lazy" decoding="async" />
        <Marks seen={seenOf(movie.progress)} liked={movie.liked} />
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
    <Link
      to={`/shows/${show.id}`}
      className="poster"
      viewTransition
      onClick={carry}
      onPointerEnter={warm}
      onFocus={warm}
    >
      <span className="poster-art">
        <img src={imageUrl("show", show.id, "poster")} alt="" loading="lazy" decoding="async" />
        <Marks seen={seenOfMany(show.watched, show.episodes, show.started)} liked={show.liked} />
      </span>
      <strong>{show.title}</strong>
      <span>{detailOf([show.year, seasonCount(show.seasons), show.rating?.toFixed(1)])}</span>
    </Link>
  );
}

/**
 * Where someone stands, as one small ring: it fills with what has been watched,
 * can hold the number of episodes left, and turns into a tick once all is seen.
 * `plain` is for a ring set in a line of text rather than on a picture.
 */
export function Ring({ seen, plain = false }: { seen: Seen; plain?: boolean }) {
  const label = seen.done ? "Seen" : seen.left ? `${seen.left} left` : `${Math.round(seen.fraction * 100)} % seen`;
  if (seen.done) {
    return (
      <span className="ring ring-done" role="img" aria-label={label}>
        <Check aria-hidden="true" />
      </span>
    );
  }
  return (
    <span className={plain ? "ring ring-plain" : "ring"} role="img" aria-label={label}>
      <svg viewBox="0 0 36 36" aria-hidden="true">
        <circle cx="18" cy="18" r="14" />
        {seen.fraction > 0 && (
          <circle cx="18" cy="18" r="14" pathLength="100" strokeDasharray={`${seen.fraction * 100} 100`} />
        )}
      </svg>
      {!plain && !!seen.left && seen.left < 100 && <b>{seen.left}</b>}
    </span>
  );
}

/** The corner marks of a poster: liked on the left, seen on the right. */
function Marks({ seen, liked }: { seen: Seen | null; liked: boolean }) {
  return (
    <>
      {liked && (
        <span className="mark-liked" role="img" aria-label="Liked">
          <Heart aria-hidden="true" />
        </span>
      )}
      {seen && (
        <span className="mark-seen">
          <Ring seen={seen} />
        </span>
      )}
    </>
  );
}

/** Sends a change of mark, then reads everything again: a like or a "seen" shows on many pages. */
function useMark() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (send: () => Promise<void>) => send(),
    onSettled: () => queryClient.invalidateQueries(),
  });
}

/** A button that is either on or off, such as "Liked" or "Seen". */
export function Toggle({
  on,
  icon,
  children,
  send,
}: {
  on: boolean;
  icon: React.ReactNode;
  children: React.ReactNode;
  send: () => Promise<void>;
}) {
  const mark = useMark();
  // The sign only jumps for a click made here, not for what was already so when the page opened.
  const [touched, setTouched] = useState(false);
  return (
    <button
      type="button"
      className={`button button-toggle${on ? " button-on" : ""}${on && touched ? " button-beat" : ""}`}
      aria-pressed={on}
      disabled={mark.isPending}
      onClick={() => {
        setTouched(true);
        mark.mutate(send);
      }}
    >
      {icon}
      {children}
    </button>
  );
}

/** A row of posters that scrolls sideways. */
export function Shelf({ children }: { children: React.ReactNode }) {
  return <div className="shelf">{children}</div>;
}

export const seasonCount = (n: number) => (n === 1 ? "1 season" : `${n} seasons`);

/** When what a play button starts would be over, said quietly beside its label. */
export function Ends({ at }: { at: string | null }) {
  return at ? <span className="button-note">{at}</span> : null;
}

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
  return show.episodes
    .slice(from)
    .map((e) => ({ videoId: e.videoId, title: show.title, detail: episodeLabel(e), showId: show.id, episodeId: e.id }));
}

/** Plays what a home card stands for: the film, or the episode and those after it. */
export function usePlayItem() {
  const player = usePlayer();
  const queryClient = useQueryClient();
  return async (item: WatchItem) => {
    if (item.kind === "movie") return player.play([{ movieId: item.id, videoId: item.videoId, title: item.title }]);
    const show = await queryClient.fetchQuery(showQuery(item.id));
    const episode = show.episodes.find((e) => e.videoId === item.videoId);
    if (episode) player.play(episodeQueue(show, episode.id));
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
