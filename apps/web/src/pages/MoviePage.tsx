import { useQuery } from "@tanstack/react-query";
import { useParams } from "react-router";
import { imageUrl, movieQuery } from "../api";
import { audio, langName, quality, runtime } from "../format";
import { usePlayer } from "../player/context";

export function MoviePage() {
  const id = Number(useParams().id);
  const { data: movie, error } = useQuery(movieQuery(id));
  const player = usePlayer();
  if (error) return <p className="muted">This film is not in the library.</p>;
  if (!movie) return null;

  const resumable = movie.progress && movie.progress.position > 30;
  const languages = [...new Set(movie.subtitles.map((t) => langName(t.lang)))];

  return (
    <section className="detail">
      <img className="detail-poster" src={imageUrl(movie.id, "poster")} alt="" />
      <div className="detail-text">
        <h1>{movie.title}</h1>
        <p className="tags">
          <span>
            {[movie.year, runtime(movie.runtime), movie.genres.slice(0, 2).join(", ")].filter(Boolean).join(" · ")}
          </span>
        </p>
        {movie.overview && <p className="overview">{movie.overview}</p>}
        <p className="actions">
          <button type="button" className="button button-primary" onClick={() => player.play(movie.id)}>
            {resumable ? "Resume" : "Play"}
          </button>
        </p>
        <dl className="facts">
          <dt>Video</dt>
          <dd>
            {quality(movie)}
            <em>
              {movie.playback.mode === "direct"
                ? "Direct play"
                : `Sound converted on the fly (${movie.playback.reason})`}
            </em>
          </dd>
          <dt>Audio</dt>
          <dd>{audio(movie) ?? "Unknown"}</dd>
          <dt>Subtitles</dt>
          <dd>{languages.length ? languages.join(", ") : "None"}</dd>
        </dl>
      </div>
    </section>
  );
}
