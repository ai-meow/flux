import { useQuery } from "@tanstack/react-query";
import { moviesQuery } from "../api";
import { MovieGrid } from "../components";

export function Movies() {
  const { data } = useQuery(moviesQuery(""));
  if (!data) return null;
  return (
    <section>
      <title>Movies · Flux</title>
      <h2>
        Movies<small>{data.length}</small>
      </h2>
      <MovieGrid movies={data} />
    </section>
  );
}
