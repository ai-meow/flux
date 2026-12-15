import { Link, NavLink, Route, Routes, useNavigate } from "react-router";
import { Home } from "./pages/Home";
import { MoviePage } from "./pages/MoviePage";
import { Movies } from "./pages/Movies";

export function App() {
  const navigate = useNavigate();
  return (
    <>
      <header className="topbar">
        <Link to="/" className="logo">
          flux
        </Link>
        <nav>
          <NavLink to="/" end>
            Home
          </NavLink>
          <NavLink to="/movies">Movies</NavLink>
        </nav>
        <search className="search">
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const q = new FormData(e.currentTarget).get("q");
              navigate(`/movies?q=${encodeURIComponent(String(q ?? ""))}`);
            }}
          >
            <input type="search" name="q" aria-label="Search films" placeholder="Search films" />
          </form>
        </search>
      </header>
      <main>
        <Routes>
          <Route path="/" element={<Home />} />
          <Route path="/movies" element={<Movies />} />
          <Route path="/movies/:id" element={<MoviePage />} />
        </Routes>
      </main>
    </>
  );
}
