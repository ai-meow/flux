import { lazy, Suspense, useEffect } from "react";
import {
  Link,
  NavLink,
  Route,
  Routes,
  useLocation,
  useNavigate,
  useNavigationType,
  useSearchParams,
} from "react-router";
import { Home } from "./pages/Home";
import { MoviePage } from "./pages/MoviePage";
import { Movies } from "./pages/Movies";
import { Search } from "./pages/Search";
import { ShowPage } from "./pages/ShowPage";
import { Shows } from "./pages/Shows";
import { useUser } from "./session";

const Settings = lazy(() => import("./pages/Settings"));

export function App() {
  const user = useUser();
  return (
    <>
      <a href="#content" className="skip">
        Skip to content
      </a>
      <ScrollToTop />
      <header className="topbar">
        <Link to="/" className="logo" aria-label="Flux, home">
          flux
        </Link>
        <nav>
          <NavLink to="/" end viewTransition>
            Home
          </NavLink>
          <NavLink to="/movies" viewTransition>
            Movies
          </NavLink>
          <NavLink to="/shows" viewTransition>
            Shows
          </NavLink>
        </nav>
        <SearchBox />
        <Link to="/settings" className="account" aria-label={`Settings for ${user.name}`}>
          <span aria-hidden="true">{user.name.charAt(0).toUpperCase()}</span>
          <span className="account-name">{user.name}</span>
        </Link>
      </header>
      <main id="content">
        <Suspense>
          <Routes>
            <Route path="/" element={<Home />} />
            <Route path="/movies" element={<Movies />} />
            <Route path="/movies/:id" element={<MoviePage />} />
            <Route path="/shows" element={<Shows />} />
            <Route path="/shows/:id" element={<ShowPage />} />
            <Route path="/search" element={<Search />} />
            <Route path="/settings/*" element={<Settings />} />
            <Route path="*" element={<NotFound />} />
          </Routes>
        </Suspense>
      </main>
    </>
  );
}

/**
 * A new page starts at its top. Going back or forward is left to the browser,
 * which puts the page where it was.
 */
function ScrollToTop() {
  const { pathname } = useLocation();
  const type = useNavigationType();
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the page changes
  useEffect(() => {
    if (type !== "POP") window.scrollTo(0, 0);
  }, [pathname]);
  return null;
}

function NotFound() {
  return (
    <section>
      <title>Not found · Flux</title>
      <h2>Nothing at this address</h2>
      <p className="actions">
        <Link to="/" className="button">
          Back to home
        </Link>
      </p>
    </section>
  );
}

/** Searches as you type: results follow the box, no need to press Enter. */
function SearchBox() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  return (
    <search className="search">
      <input
        type="search"
        aria-label="Search films, shows, people and themes"
        placeholder="Search films, shows, people"
        defaultValue={params.get("q") ?? ""}
        onChange={(e) => {
          const q = e.currentTarget.value;
          navigate(q ? `/search?q=${encodeURIComponent(q)}` : "/", { replace: true });
        }}
      />
    </search>
  );
}
