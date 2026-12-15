import { lazy, Suspense } from "react";
import { Link, NavLink, Route, Routes, useNavigate, useSearchParams } from "react-router";
import { Home } from "./pages/Home";
import { MoviePage } from "./pages/MoviePage";
import { Movies } from "./pages/Movies";
import { useUser } from "./session";

const Settings = lazy(() => import("./pages/Settings"));

export function App() {
  const user = useUser();
  return (
    <>
      <header className="topbar">
        <Link to="/" className="logo">
          flux
        </Link>
        <nav>
          <NavLink to="/" end viewTransition>
            Home
          </NavLink>
          <NavLink to="/movies" viewTransition>
            Movies
          </NavLink>
        </nav>
        <Search />
        <Link to="/settings" className="account" aria-label={`Settings for ${user.name}`}>
          <span aria-hidden="true">{user.name.charAt(0).toUpperCase()}</span>
          {user.name}
        </Link>
      </header>
      <main>
        <Suspense>
          <Routes>
            <Route path="/" element={<Home />} />
            <Route path="/movies" element={<Movies />} />
            <Route path="/movies/:id" element={<MoviePage />} />
            <Route path="/settings/*" element={<Settings />} />
          </Routes>
        </Suspense>
      </main>
    </>
  );
}

/** Searches as you type: results follow the box, no need to press Enter. */
function Search() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  return (
    <search className="search">
      <input
        type="search"
        aria-label="Search films, people and themes"
        placeholder="Search films, people, themes"
        defaultValue={params.get("q") ?? ""}
        onChange={(e) => {
          const q = e.currentTarget.value;
          navigate(q ? `/movies?q=${encodeURIComponent(q)}` : "/movies", { replace: true });
        }}
      />
    </search>
  );
}
