import { useQuery } from "@tanstack/react-query";
import { Check, Heart } from "lucide-react";
import { useState } from "react";
import { Link, useParams } from "react-router";
import { type Episode, imageUrl, marks, showQuery, stillUrl } from "../api";
import { Back, Ends, episodeQueue, Ring, seasonCount, Title, Toggle } from "../components";
import { endsAt, episodeLabel, episodeSeen, runtime, seenOfMany, timeLeft } from "../format";
import { usePlayer } from "../player/context";

const watched = (e: Episode) => episodeSeen(e.progress)?.done ?? false;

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
  const season = picked ?? upNext?.season ?? seasons[0] ?? 1;
  const play = (episode: Episode) => player.play(episodeQueue(show, episode.id));
  const inSeason = (n: number) => show.episodes.filter((e) => e.season === n);
  const seasonSeen = inSeason(season).every(watched);
  const seasonName = season === 0 ? "specials" : `season ${season}`;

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
          <p className="actions">
            {upNext && (
              <button type="button" className="button button-primary" onClick={() => play(upNext)}>
                {upNext.progress && !watched(upNext) ? "Resume" : "Play"} {episodeLabel({ ...upNext, title: null })}
                <Ends at={endsAt(upNext.runtime ?? show.runtime, watched(upNext) ? null : upNext.progress)} />
              </button>
            )}
            <Toggle
              on={show.liked}
              icon={<Heart aria-hidden="true" />}
              send={() => marks.like("show", show.id, !show.liked)}
            >
              {show.liked ? "Liked" : "Like"}
            </Toggle>
            <Toggle
              on={seasonSeen}
              icon={<Check aria-hidden="true" />}
              send={() => marks.watchShow(show.id, season, !seasonSeen)}
            >
              {seasonSeen ? `Seen: ${seasonName}` : `Mark ${seasonName} as seen`}
            </Toggle>
          </p>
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
          <dt>Seen</dt>
          <dd>
            {show.watched} of {show.episodes.length}
          </dd>
        </dl>
      </section>

      <section>
        {seasons.length > 1 ? (
          <p className="chips">
            {seasons.map((n) => {
              const episodes = inSeason(n);
              const count = episodes.filter(watched).length;
              const seen = seenOfMany(
                count,
                episodes.length,
                episodes.some((e) => e.progress),
              ) ?? { fraction: 0, done: false };
              return (
                <button
                  key={n}
                  type="button"
                  aria-pressed={n === season}
                  className={`tag${n === season ? " tag-on" : ""}`}
                  onClick={() => setPicked(n)}
                >
                  {n === 0 ? "Specials" : `Season ${n}`}
                  <Ring seen={seen} plain />
                  {!seen.done && (
                    <span className="muted">
                      {count} / {episodes.length}
                    </span>
                  )}
                </button>
              );
            })}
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
                  </span>
                  <span className="episode-text">
                    <strong>
                      {episode.number}. {episode.title ?? "Untitled"}
                    </strong>
                    <span className="muted">
                      {[runtime(episode.runtime), episode.airDate].filter(Boolean).join(" · ")}
                    </span>
                    {episode.overview && <span className="episode-overview">{episode.overview}</span>}
                  </span>
                  <EpisodeState episode={episode} />
                </button>
              </li>
            ))}
        </ol>
      </section>
    </>
  );
}

/** At the end of an episode's row: how much is left of it, or that it is seen. */
function EpisodeState({ episode }: { episode: Episode }) {
  const seen = episodeSeen(episode.progress);
  if (!seen) return null;
  return (
    <span className="episode-state">
      {!seen.done && episode.progress && <span>{timeLeft(episode.progress)}</span>}
      <Ring seen={seen} plain />
    </span>
  );
}
