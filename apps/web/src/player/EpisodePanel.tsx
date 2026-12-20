import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { useState } from "react";
import { showQuery, stillUrl } from "../api";
import { episodeQueue, Ring } from "../components";
import { episodeSeen, runtime } from "../format";
import { usePlayer } from "./context";

interface Props {
  showId: number;
  /** The episode on screen. */
  videoId: number;
  onClose: () => void;
}

const seasonName = (n: number) => (n === 0 ? "Specials" : `Season ${n}`);

// A stable ref centers only when the current row mounts, never on playback ticks.
function centerCurrent(row: HTMLLIElement | null) {
  row?.scrollIntoView({ block: "center" });
}

/** The show's episodes, season by season, without leaving the player. */
export function EpisodePanel({ showId, videoId, onClose }: Props) {
  const player = usePlayer();
  const { data: show } = useQuery(showQuery(showId));
  const [picked, setPicked] = useState<number | null>(null);
  const seasons = [...new Set(show?.episodes.map((e) => e.season))];
  // Opens on the season being watched.
  const season = picked ?? show?.episodes.find((e) => e.videoId === videoId)?.season ?? seasons[0];

  return (
    <aside className="panel panel-episodes" aria-label="Episodes">
      <div className="panel-head">
        <h2>Episodes</h2>
        <button type="button" className="round" aria-label="Close" onClick={onClose}>
          <X aria-hidden="true" />
        </button>
      </div>
      {seasons.length > 1 && (
        <p className="chips">
          {seasons.map((n) => (
            <button
              key={n}
              type="button"
              aria-pressed={n === season}
              className={`tag${n === season ? " tag-on" : ""}`}
              onClick={() => setPicked(n)}
            >
              {seasonName(n)}
            </button>
          ))}
        </p>
      )}
      <ol key={season} className="episodes">
        {show?.episodes
          .filter((e) => e.season === season)
          .map((episode) => {
            const current = episode.videoId === videoId;
            const seen = episodeSeen(episode.progress);
            return (
              <li key={episode.id} ref={current ? centerCurrent : undefined}>
                <button
                  type="button"
                  className="episode"
                  aria-current={current || undefined}
                  onClick={() => (current ? onClose() : player.play(episodeQueue(show, episode.id)))}
                >
                  <span className="episode-art">
                    <img src={stillUrl(episode.id)} alt="" loading="lazy" decoding="async" />
                  </span>
                  <span className="episode-text">
                    <strong>
                      {episode.number}. {episode.title ?? "Untitled"}
                    </strong>
                    <span className="muted">{current ? "Playing now" : runtime(episode.runtime)}</span>
                  </span>
                  {seen && !current && (
                    <span className="episode-state">
                      <Ring seen={seen} plain />
                    </span>
                  )}
                </button>
              </li>
            );
          })}
      </ol>
    </aside>
  );
}
