import "@fontsource-variable/inter";
import "@fontsource-variable/space-grotesk";
import "./tokens.css";
import "./styles.css";
import { QueryCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter } from "react-router";
import { App } from "./App";
import { ApiError, authQuery } from "./api";
import { PlayerProvider } from "./player/PlayerProvider";
import { SessionGate } from "./session";

const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 30_000, retry: 1 } },
  queryCache: new QueryCache({
    // A session that ended anywhere brings the sign-in screen back.
    onError: (error) => {
      if (error instanceof ApiError && error.status === 401) void queryClient.invalidateQueries(authQuery);
    },
  }),
});

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <SessionGate>
        <BrowserRouter>
          <PlayerProvider>
            <App />
          </PlayerProvider>
        </BrowserRouter>
      </SessionGate>
    </QueryClientProvider>
  </StrictMode>,
);
