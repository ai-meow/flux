import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Link, useParams } from "react-router";
import { type Episode, imageUrl, showQuery, stillUrl } from "../api";
import { Back, Bar, episodeQueue, seasonCount, Title } from "../components";
import { episodeLabel, runtime } from "../format";
import { usePlayer } from "../player/context";

const watched = (e: Episode) => !!e.progress && e.progress.position >= e.progress.duration * 0.95;

export function ShowPage() {
  const id = Number(useParams().id);
  const { data: show, error } = useQuery(showQuery(id));
  const player = usePlayer();
  const [picked, setPicked] = useState<number | null>(null);
  if (error) return <p className="muted">This show is not in the library.</p>;
  if (!show) return null;

  const upNext = show.episodes.find((e) => e.id === show.upNext);
  const seasons = [...new Set(show.episodes.map((e) => e.season))];
  // Opens on the season being watched.
  const season = picked ?? upNext?.season ?? seasons[0];
  const play = (episode: Episode) => player.play(episodeQueue(show, episode.id));

  return (
    <>
      <title>{`${show.title} · Flux`}</title>
      <section className="hero hero-detail">
        <Back to="/shows" label="Shows" />
        <img src={imageUrl("show", show.id, "backdrop")} alt="" />
        <div className="hero-text">
          <Title owner="show" of={show} />
          <p className="tags">
            <span>
              {[show.year, seasonCount(show.seasons), show.genres.slice(0, 3).join(", ")].filter(Boolean).join(" · ")}
            </span>
            {show.certification && <span className="tag">{show.certification}</span>}
            {show.ended && <span className="tag">Ended</span>}
          </p>
          {upNext && (
            <p className="actions">
              <button type="button" className="button button-primary" onClick={() => play(upNext)}>
                {upNext.progress ? "Resume" : "Play"} {episodeLabel({ ...upNext, title: null })}
              </button>
              {upNext.title && <span>{upNext.title}</span>}
            </p>
          )}
        </div>
      </section>

      <section className="about">
        <div className="about-text">
          {show.rating && (
            <p className="scores">
              <span>
                <strong>{show.rating.toFixed(1)}</strong>
                <span>TMDB</span>
              </span>
            </p>
          )}
          {show.overview && <p className="overview">{show.overview}</p>}
        </div>
        <dl className="facts">
          {show.network && (
            <>
              <dt>Network</dt>
              <dd>
                <Link to={`/search?q=${encodeURIComponent(show.network)}`}>{show.network}</Link>
              </dd>
            </>
          )}
          <dt>Episodes</dt>
          <dd>
            {show.episodes.length} here{show.runtime ? ` · about ${runtime(show.runtime)} each` : ""}
          </dd>
        </dl>
      </section>

      <section>
        {seasons.length > 1 ? (
          <p className="chips">
            {seasons.map((n) => (
              <button
                key={n}
                type="button"
                aria-pressed={n === season}
                className={`tag${n === season ? " tag-on" : ""}`}
                onClick={() => setPicked(n)}
              >
                {n === 0 ? "Specials" : `Season ${n}`}
              </button>
            ))}
          </p>
        ) : (
          <h2>{season === 0 ? "Specials" : `Season ${season}`}</h2>
        )}
        <ol className="episodes">
          {show.episodes
            .filter((e) => e.season === season)
            .map((episode) => (
              <li key={episode.id}>
                <button type="button" className="episode" onClick={() => play(episode)}>
                  <span className="episode-art">
                    <img src={stillUrl(episode.id)} alt="" loading="lazy" decoding="async" />
                    {episode.progress && <Bar value={episode.progress.position / episode.progress.duration} />}
                  </span>
                  <span className="episode-text">
                    <strong>
                      {episode.number}. {episode.title ?? "Untitled"}
                    </strong>
                    <span className="muted">
                      {[runtime(episode.runtime), episode.airDate, watched(episode) && "Watched"]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                    {episode.overview && <span className="episode-overview">{episode.overview}</span>}
                  </span>
                </button>
              </li>
            ))}
        </ol>
      </section>
    </>
  );
}
