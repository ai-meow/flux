import { Link } from "react-router";
import { imageUrl, type MovieCard } from "./api";
import { runtime, timeLeft } from "./format";
import { usePlayer } from "./player/context";

export function Poster({ movie }: { movie: MovieCard }) {
  return (
    <Link to={`/movies/${movie.id}`} className="poster">
      <img src={imageUrl(movie.id, "poster")} alt="" loading="lazy" />
      <strong>{movie.title}</strong>
      <span>{[movie.year, runtime(movie.runtime)].filter(Boolean).join(" · ")}</span>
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
