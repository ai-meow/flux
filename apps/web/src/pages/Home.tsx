import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router";
import { arrivingQuery, homeQuery, imageUrl } from "../api";
import { Bar, Grid, ResumeCard, Title } from "../components";
import { audio, quality, runtime, timeLeft } from "../format";
import { usePlayer } from "../player/context";

export function Home() {
  const { data } = useQuery(homeQuery);
  const arriving = useQuery(arrivingQuery).data ?? [];
  const player = usePlayer();
  if (!data) return null;

  const [resume, ...others] = data.continue;
  const hero = resume ?? data.recent[0];

  return (
    <>
      {hero && (
        <section className="hero">
          <img src={imageUrl(hero.id, "backdrop")} alt="" />
          <div className="hero-text">
            <p className="eyebrow">{resume ? "Pick up where you left off" : "Just added"}</p>
            <Title movie={hero} />
            <p className="tags">
              <span>{[hero.year, runtime(hero.runtime)].filter(Boolean).join(" · ")}</span>
              {[quality(hero), audio(hero)].filter(Boolean).map((tag) => (
                <span key={tag} className="tag">
                  {tag}
                </span>
              ))}
            </p>
            {hero.progress && (
              <p className="hero-progress">
                <Bar value={hero.progress.position / hero.progress.duration} />
                <span>{timeLeft(hero.progress)}</span>
              </p>
            )}
            <p className="actions">
              <button type="button" className="button button-primary" onClick={() => player.play(hero.id)}>
                {resume ? "Resume" : "Play"}
              </button>
              <Link to={`/movies/${hero.id}`} className="button" viewTransition>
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
            {others.map((movie) => (
              <ResumeCard key={movie.id} movie={movie} />
            ))}
          </div>
        </section>
      )}

      <section>
        <h2>Recently added</h2>
        <Grid movies={data.recent.filter((m) => m.id !== hero?.id)} />
      </section>

      {arriving.length > 0 && (
        <section>
          <h2>Arriving</h2>
          <div className="arriving">
            {arriving.map((item) => (
              <article key={item.id}>
                <p>
                  <strong>{item.title ?? "Unknown film"}</strong>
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
