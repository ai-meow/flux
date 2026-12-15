import { useQueryClient } from "@tanstack/react-query";
import { Link } from "react-router";
import { imageUrl, type MovieCard, movieQuery } from "./api";
import { runtime, timeLeft } from "./format";
import { usePlayer } from "./player/context";

export function Poster({ movie }: { movie: MovieCard }) {
  const queryClient = useQueryClient();
  // Fetch the film page as soon as the pointer or focus reaches the poster: by the click, it is there.
  const warm = () => void queryClient.prefetchQuery(movieQuery(movie.id));
  return (
    <Link to={`/movies/${movie.id}`} className="poster" viewTransition onPointerEnter={warm} onFocus={warm}>
      <img src={imageUrl(movie.id, "poster")} alt="" loading="lazy" decoding="async" />
      <strong>{movie.title}</strong>
      <span>{[movie.year, runtime(movie.runtime), movie.ratings.imdb?.toFixed(1)].filter(Boolean).join(" · ")}</span>
    </Link>
  );
}

/** A wide card that resumes the film when clicked. */
export function ResumeCard({ movie }: { movie: MovieCard }) {
  const player = usePlayer();
  const progress = movie.progress;
  return (
    <button type="button" className="resume" onClick={() => player.play(movie.id)}>
      <span className="resume-art">
        <img src={imageUrl(movie.id, "backdrop")} alt="" loading="lazy" />
        <strong>{movie.title}</strong>
      </span>
      {progress && <Bar value={progress.position / progress.duration} />}
      <span className="resume-meta">
        <span>{movie.year}</span>
        {progress && <span>{timeLeft(progress)}</span>}
      </span>
    </button>
  );
}

export function Bar({ value }: { value: number }) {
  return (
    <span className="bar" aria-hidden="true">
      <span style={{ width: `${Math.min(100, Math.max(0, value * 100))}%` }} />
    </span>
  );
}

export function Grid({ movies }: { movies: MovieCard[] }) {
  return (
    <div className="grid">
      {movies.map((movie) => (
        <Poster key={movie.id} movie={movie} />
      ))}
    </div>
  );
}

/** The film's own title artwork when there is one, plain text otherwise. */
export function Title({ movie }: { movie: MovieCard }) {
  return (
    <h1>
      {movie.hasLogo ? <img className="title-logo" src={imageUrl(movie.id, "logo")} alt={movie.title} /> : movie.title}
    </h1>
  );
}
