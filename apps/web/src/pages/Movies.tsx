import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useSearchParams } from "react-router";
import { moviesQuery } from "../api";
import { Grid } from "../components";

export function Movies() {
  const [params] = useSearchParams();
  const q = params.get("q") ?? "";
  // The previous results stay on screen while the next ones load: no flicker while typing.
  const { data } = useQuery({ ...moviesQuery(q), placeholderData: keepPreviousData });
  if (!data) return null;
  return (
    <section>
      <h2>{q ? `“${q}” · ${data.length} found` : `Movies · ${data.length}`}</h2>
      <Grid movies={data} />
    </section>
  );
}
