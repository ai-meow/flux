import { useQuery } from "@tanstack/react-query";
import { useSearchParams } from "react-router";
import { moviesQuery } from "../api";
import { Grid } from "../components";

export function Movies() {
  const [params] = useSearchParams();
  const q = params.get("q") ?? "";
  const { data } = useQuery(moviesQuery(q));
  if (!data) return null;
  return (
    <section>
      <h2>{q ? `“${q}” · ${data.length} found` : `Movies · ${data.length}`}</h2>
      <Grid movies={data} />
    </section>
  );
}
