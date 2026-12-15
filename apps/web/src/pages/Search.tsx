import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useSearchParams } from "react-router";
import { moviesQuery, showsQuery } from "../api";
import { MovieGrid, ShowGrid } from "../components";

export function Search() {
  const [params] = useSearchParams();
  const q = params.get("q") ?? "";
  // The previous results stay on screen while the next ones load: no flicker while typing.
  const movies = useQuery({ ...moviesQuery(q), placeholderData: keepPreviousData }).data;
  const shows = useQuery({ ...showsQuery(q), placeholderData: keepPreviousData }).data;
  if (!movies || !shows) return null;
  if (!movies.length && !shows.length)
    return <p className="muted">Nothing found for “{q}”. Try a title, a person or a theme.</p>;
  return (
    <>
      <title>{`${q} · Flux`}</title>
      {shows.length > 0 && (
        <section>
          <h2>
            Shows for <mark>{q}</mark>
            <small>{shows.length}</small>
          </h2>
          <ShowGrid shows={shows} />
        </section>
      )}
      {movies.length > 0 && (
        <section>
          <h2>
            Movies for <mark>{q}</mark>
            <small>{movies.length}</small>
          </h2>
          <MovieGrid movies={movies} />
        </section>
      )}
    </>
  );
}
