import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router";
import { arrivingQuery, homeQuery, imageUrl, type MovieCard, type WatchItem } from "../api";
import { Bar, itemLink, MovieGrid, ResumeCard, ShowGrid, Title, usePlayItem } from "../components";
import { runtime, timeLeft } from "../format";

const asItem = (movie: MovieCard): WatchItem => ({
  kind: "movie",
  id: movie.id,
  videoId: movie.videoId,
  title: movie.title,
  hasLogo: movie.hasLogo,
  detail: [movie.year, runtime(movie.runtime)].filter(Boolean).join(" · "),
  image: imageUrl("movie", movie.id, "backdrop"),
  progress: null,
});

export function Home() {
  const { data } = useQuery(homeQuery);
  const arriving = useQuery(arrivingQuery).data ?? [];
  const play = usePlayItem();
  if (!data) return null;

  const [resume, ...others] = data.continue;
  const latest = data.recentMovies[0];
  const hero = resume ?? (latest && asItem(latest));

  return (
    <>
      {hero && (
        <section className="hero">
          <img src={hero.image} alt="" />
          <div className="hero-text">
            <p className="eyebrow">
              {resume ? (resume.progress ? "Pick up where you left off" : "Next episode") : "Just added"}
            </p>
            <Title owner={hero.kind === "movie" ? "movie" : "show"} of={hero} />
            <p className="tags">
              <span>{hero.detail}</span>
            </p>
            {hero.progress && (
              <p className="hero-progress">
                <Bar value={hero.progress.position / hero.progress.duration} />
                <span>{timeLeft(hero.progress)}</span>
              </p>
            )}
            <p className="actions">
              <button type="button" className="button button-primary" onClick={() => void play(hero)}>
                {hero.progress ? "Resume" : "Play"}
              </button>
              <Link to={itemLink(hero)} className="button" viewTransition>
                Details
              </Link>
            </p>
          </div>
        </section>
      )}

      {others.length > 0 && (
        <section>
          <h2>Continue watching</h2>
          <div className="resume-row">
            {others.map((item) => (
              <ResumeCard key={item.videoId} item={item} />
            ))}
          </div>
        </section>
      )}

      <section>
        <h2>Films just added</h2>
        <MovieGrid movies={data.recentMovies.filter((m) => !(hero?.kind === "movie" && m.id === hero.id))} />
      </section>

      {data.recentShows.length > 0 && (
        <section>
          <h2>Shows just added</h2>
          <ShowGrid shows={data.recentShows} />
        </section>
      )}

      {arriving.length > 0 && (
        <section>
          <h2>Arriving</h2>
          <div className="arriving">
            {arriving.map((item, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: a download has no id of its own here
              <article key={i}>
                <p>
                  <strong>{item.title ?? "Unknown title"}</strong>
                  <span>{item.percent} %</span>
                </p>
                <Bar value={item.percent / 100} />
              </article>
            ))}
          </div>
        </section>
      )}
    </>
  );
}
