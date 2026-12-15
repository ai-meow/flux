import { useQuery } from "@tanstack/react-query";
import { showsQuery } from "../api";
import { ShowGrid } from "../components";

export function Shows() {
  const { data } = useQuery(showsQuery(""));
  if (!data) return null;
  return (
    <section>
      <title>Shows · Flux</title>
      <h2>
        Shows<small>{data.length}</small>
      </h2>
      <ShowGrid shows={data} />
    </section>
  );
}
