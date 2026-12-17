import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router";
import { arrivingQuery, type HomeRow, homeQuery, imageUrl, type MovieCard, type WatchItem } from "../api";
import { Bar, itemLink, MoviePoster, ResumeCard, Shelf, ShowPoster, Title, usePlayItem } from "../components";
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

/** The two rows of new arrivals fill the page's width; the others scroll sideways. */
function Row({ row, without }: { row: HomeRow; without?: number }) {
  const posters =
    row.kind === "movies"
      ? row.items.filter((m) => m.id !== without).map((movie) => <MoviePoster key={movie.id} movie={movie} />)
      : row.items.map((show) => <ShowPoster key={show.id} show={show} />);
  return (
    <section>
      <h2>{row.title}</h2>
      {row.id.startsWith("new-") ? <div className="grid">{posters}</div> : <Shelf>{posters}</Shelf>}
    </section>
  );
}

export function Home() {
  const { data } = useQuery(homeQuery);
  const arriving = useQuery(arrivingQuery).data ?? [];
  const play = usePlayItem();
  if (!data) return null;

  const [resume, ...others] = data.continue;
  const newFilms = data.rows.find((row) => row.id === "new-films");
  const latest = newFilms?.kind === "movies" ? newFilms.items[0] : undefined;
  const hero = resume ?? (latest && asItem(latest));

  return (
    <>
      <title>Flux</title>
      {hero && (
        <section className="hero">
          <img src={hero.image} alt="" />
          <div className="hero-text">
            <Title owner={hero.kind === "movie" ? "movie" : "show"} of={hero} />
            <p className="tags">
              <span>{resume ? hero.detail : `Just added · ${hero.detail}`}</span>
            </p>
            {hero.progress && (
              <p className="hero-progress">
                <Bar value={hero.progress.position / hero.progress.duration} />
                <span>{timeLeft(hero.progress)}</span>
              </p>
            )}
            <p className="actions">
              <button type="button" className="button button-primary" onClick={() => void play(hero)}>
                {hero.progress ? "Resume" : hero.kind === "episode" ? "Play next episode" : "Play"}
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

      {data.rows.map((row) => (
        // The film shown large at the top is not repeated just under it.
        <Row key={row.id} row={row} without={row.id === "new-films" && hero?.kind === "movie" ? hero.id : undefined} />
      ))}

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
