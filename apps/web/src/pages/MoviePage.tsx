import { useQuery } from "@tanstack/react-query";
import { Check, Heart } from "lucide-react";
import { Link, useParams } from "react-router";
import { imageUrl, type Movie, marks, mediaQuery, movieQuery, personImageUrl } from "../api";
import { Back, Ends, Title, Toggle } from "../components";
import { audio, endsAt, langName, quality, runtime, seenOf } from "../format";
import { usePlayer } from "../player/context";

const CREW_LABELS: Record<string, string> = {
  "Director of Photography": "Photography",
  "Original Music Composer": "Music",
};

const search = (q: string) => `/search?q=${encodeURIComponent(q)}`;

export function MoviePage() {
  const id = Number(useParams().id);
  const { data: movie, error } = useQuery(movieQuery(id));
  // Fetched ahead, so pressing Play does not wait for the file to be inspected.
  const media = useQuery({ ...mediaQuery(movie?.videoId ?? 0), enabled: !!movie }).data;
  const player = usePlayer();
  if (error) return <p className="muted">This film is not in the library.</p>;
  if (!movie) return null;

  const seen = seenOf(movie.progress)?.done ?? false;
  const resumable = movie.progress && movie.progress.position > 30 && !seen;
  const languages = [...new Set(media?.subtitles.map((t) => langName(t.lang)))];
  const directors = movie.crew.filter((p) => p.role === "Director");
  const crew = Object.entries(Object.groupBy(movie.crew, (p) => p.role ?? ""));

  return (
    <>
      <title>{`${movie.title} · Flux`}</title>
      <section className="hero hero-detail">
        <Back to="/movies" label="Movies" />
        <img src={imageUrl("movie", movie.id, "backdrop")} alt="" />
        <div className="hero-text">
          <div>
            <Title owner="movie" of={movie} />
            {movie.originalTitle && <p className="original-title">{movie.originalTitle}</p>}
          </div>
          <p className="tags">
            <span>
              {[movie.year, runtime(movie.runtime), movie.genres.slice(0, 3).join(", ")].filter(Boolean).join(" · ")}
            </span>
            {movie.certification && <span className="tag">{movie.certification}</span>}
          </p>
          <p className="actions">
            <button
              type="button"
              className="button button-primary"
              onClick={() => player.play([{ movieId: movie.id, videoId: movie.videoId, title: movie.title }])}
            >
              {resumable ? "Resume" : "Play"}
              <Ends at={endsAt(movie.runtime, resumable ? movie.progress : null)} />
            </button>
            {movie.trailer && (
              <a
                className="button"
                href={`https://www.youtube.com/watch?v=${movie.trailer}`}
                target="_blank"
                rel="noreferrer"
              >
                Trailer
              </a>
            )}
            <Toggle
              on={movie.liked}
              icon={<Heart aria-hidden="true" />}
              send={() => marks.like("movie", movie.id, !movie.liked)}
            >
              {movie.liked ? "Liked" : "Like"}
            </Toggle>
            <Toggle on={seen} icon={<Check aria-hidden="true" />} send={() => marks.watchVideo(movie.videoId, !seen)}>
              {seen ? "Seen" : "Mark as seen"}
            </Toggle>
          </p>
        </div>
      </section>

      <section className="about">
        <div className="about-text">
          <Scores movie={movie} />
          {directors.length > 0 && (
            <p>
              <span className="muted">Directed by </span>
              {directors.map((p, i) => (
                <span key={p.id}>
                  {i > 0 && ", "}
                  <Link to={search(p.name)}>{p.name}</Link>
                </span>
              ))}
            </p>
          )}
          {movie.overview && <p className="overview">{movie.overview}</p>}
        </div>
        <dl className="facts">
          <dt>Video</dt>
          <dd>
            {quality(movie)}
            {media && (
              <em>
                {media.playback.mode === "direct" ? "Plays as it is" : "Repackaged for the browser, picture untouched"}
              </em>
            )}
          </dd>
          <dt>Audio</dt>
          <dd>{[audio(movie), movie.originalLanguage].filter(Boolean).join(" · ") || "Unknown"}</dd>
          <dt>Subtitles</dt>
          <dd>{media ? languages.join(", ") || "None" : "…"}</dd>
          {crew
            .filter(([job]) => job !== "Director")
            .map(([job, people]) => (
              <Fact key={job} label={CREW_LABELS[job] ?? job}>
                {people?.map((p) => p.name).join(", ")}
              </Fact>
            ))}
          {movie.studio && (
            <Fact label="Studio">
              <Link to={search(movie.studio)}>{movie.studio}</Link>
            </Fact>
          )}
          {movie.collection && (
            <Fact label="Collection">
              <Link to={search(movie.collection)}>{movie.collection}</Link>
            </Fact>
          )}
        </dl>
      </section>

      {movie.cast.length > 0 && (
        <section>
          <h2>Cast</h2>
          <div className="cast">
            {movie.cast.map((person) => (
              <Link key={`${person.id}-${person.role}`} to={search(person.name)} className="person">
                {person.hasImage ? (
                  <img src={personImageUrl(person.id)} alt="" loading="lazy" />
                ) : (
                  <span className="person-blank" aria-hidden="true">
                    {person.name.charAt(0)}
                  </span>
                )}
                <strong>{person.name}</strong>
                <span>{person.role}</span>
              </Link>
            ))}
          </div>
        </section>
      )}

      {movie.keywords.length > 0 && (
        <section>
          <h2>Themes</h2>
          <p className="chips">
            {movie.keywords.map((keyword) => (
              <Link key={keyword} to={search(keyword)} className="tag">
                {keyword}
              </Link>
            ))}
          </p>
        </section>
      )}
    </>
  );
}

function Fact({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <>
      <dt>{label}</dt>
      <dd>{children}</dd>
    </>
  );
}

function Scores({ movie }: { movie: Movie }) {
  const { imdb, tmdb, metacritic, rottenTomatoes } = movie.ratings;
  const scores = [
    imdb && {
      source: "IMDb",
      value: imdb.toFixed(1),
      href: movie.imdbId && `https://www.imdb.com/title/${movie.imdbId}/`,
    },
    tmdb && {
      source: "TMDB",
      value: tmdb.toFixed(1),
      href: movie.tmdbId && `https://www.themoviedb.org/movie/${movie.tmdbId}`,
    },
    metacritic && { source: "Metacritic", value: String(Math.round(metacritic)), href: null },
    rottenTomatoes && { source: "Rotten Tomatoes", value: `${Math.round(rottenTomatoes)} %`, href: null },
  ].filter((score) => !!score);
  if (!scores.length) return null;
  return (
    <p className="scores">
      {scores.map(({ source, value, href }) => {
        const body = (
          <>
            <strong>{value}</strong>
            <span>{source}</span>
          </>
        );
        return href ? (
          <a key={source} href={href} target="_blank" rel="noreferrer">
            {body}
          </a>
        ) : (
          <span key={source}>{body}</span>
        );
      })}
    </p>
  );
}
