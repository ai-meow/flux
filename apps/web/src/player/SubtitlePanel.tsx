import type { SubtitleTrack } from "../api";
import { langCode, langName } from "../format";
import type { SubtitlePrefs, SubtitleSize } from "./subtitles";

interface Props {
  tracks: SubtitleTrack[];
  prefs: SubtitlePrefs;
  offset: number;
  onPrefs: (patch: Partial<SubtitlePrefs>) => void;
  onOffset: (offset: number) => void;
  onClose: () => void;
}

const SIZES: SubtitleSize[] = ["S", "M", "L"];

export function SubtitlePanel({ tracks, prefs, offset, onPrefs, onOffset, onClose }: Props) {
  // One choice per language: the first text track wins.
  const languages = new Map<string, SubtitleTrack>();
  for (const track of tracks) {
    const code = langCode(track.lang);
    if (track.text && code && !languages.has(code)) languages.set(code, track);
  }
  const pictureOnly = tracks.filter((t) => !t.text).length;
  const sign = offset > 0 ? "+" : offset < 0 ? "−" : "";

  const line = (label: string, key: "main" | "second") => (
    <fieldset>
      <legend>{label}</legend>
      <Choice on={!languages.has(prefs[key] ?? "")} onPick={() => onPrefs({ [key]: null })} label="Off" />
      {[...languages].map(([code, track]) => (
        <Choice
          key={code}
          on={prefs[key] === code}
          onPick={() => onPrefs({ [key]: code })}
          label={langName(code)}
          note={track.external ? "File" : "In the video"}
        />
      ))}
    </fieldset>
  );

  return (
    <aside className="panel" aria-label="Subtitles">
      <div className="panel-head">
        <h2>Subtitles</h2>
        <button type="button" className="round" aria-label="Close" onClick={onClose}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M5 5l14 14M19 5L5 19" />
          </svg>
        </button>
      </div>
      {languages.size === 0 && <p className="muted">This film has no text subtitles.</p>}
      {languages.size > 0 && line("Main line", "main")}
      {languages.size > 1 && line("Second line", "second")}
      <fieldset>
        <legend>Size</legend>
        <div className="segments">
          {SIZES.map((size) => (
            <Choice key={size} on={prefs.size === size} onPick={() => onPrefs({ size })} label={size} />
          ))}
        </div>
      </fieldset>
      <fieldset>
        <legend>Timing</legend>
        <div className="stepper">
          <button
            type="button"
            className="choice"
            aria-label="Subtitles earlier"
            onClick={() => onOffset(offset - 0.1)}
          >
            −
          </button>
          <output>
            {sign}
            {Math.abs(offset).toFixed(1)} s
          </output>
          <button type="button" className="choice" aria-label="Subtitles later" onClick={() => onOffset(offset + 0.1)}>
            +
          </button>
        </div>
      </fieldset>
      {pictureOnly > 0 && (
        <p className="muted">
          {pictureOnly} more {pictureOnly === 1 ? "track is" : "tracks are"} stored as pictures and cannot be shown yet.
        </p>
      )}
    </aside>
  );
}

function Choice({ on, onPick, label, note }: { on: boolean; onPick: () => void; label: string; note?: string }) {
  return (
    <button type="button" className="choice" aria-pressed={on} onClick={onPick}>
      <span>{label}</span>
      {note && <small>{note}</small>}
    </button>
  );
}
