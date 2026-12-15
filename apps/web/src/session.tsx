import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useState } from "react";
import { ApiError, auth, authQuery, type SubtitlePrefs, type User } from "./api";
import { DEFAULT_PREFS } from "./player/subtitles";

/** The signed-in user. Only call below `SessionGate`. */
export function useUser(): User {
  const user = useQuery(authQuery).data?.user;
  if (!user) throw new Error("useUser needs a signed-in user");
  return user;
}

/** Subtitle preferences live on the account, so every device shares them. */
export function useSubtitlePrefs(): [SubtitlePrefs, (prefs: SubtitlePrefs) => void] {
  const user = useUser();
  const queryClient = useQueryClient();
  const save = (subtitles: SubtitlePrefs) => {
    const prefs = { ...user.prefs, subtitles };
    // Shown at once; the server catches up in the background.
    queryClient.setQueryData(authQuery.queryKey, (state) => state && { ...state, user: { ...user, prefs } });
    void auth.savePrefs(prefs);
  };
  return [{ ...DEFAULT_PREFS, ...user.prefs.subtitles }, save];
}

/** Shows the app only to a signed-in user; otherwise the sign-in or first-run screen. */
export function SessionGate({ children }: { children: ReactNode }) {
  const { data } = useQuery(authQuery);
  if (!data) return null;
  if (data.user) return children;
  return <SignIn firstRun={data.needsSetup} />;
}

function SignIn({ firstRun }: { firstRun: boolean }) {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const submit = useMutation({
    mutationFn: () => (firstRun ? auth.setUp(name, password) : auth.signIn(name, password)),
    onSuccess: () => queryClient.invalidateQueries(),
  });
  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    submit.mutate();
  };

  return (
    <form className="signin" onSubmit={onSubmit}>
      <span className="logo">flux</span>
      <h1>{firstRun ? "Create the admin account" : "Sign in"}</h1>
      {firstRun && <p className="muted">This first account manages the server and the other accounts.</p>}
      <label>
        Name
        <input value={name} onChange={(e) => setName(e.target.value)} autoComplete="username" required />
      </label>
      <label>
        Password
        <input
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          autoComplete={firstRun ? "new-password" : "current-password"}
          minLength={firstRun ? 8 : undefined}
          required
        />
      </label>
      <ErrorLine error={submit.error} unauthorized="Wrong name or password." />
      <button type="submit" className="button button-primary" disabled={submit.isPending}>
        {firstRun ? "Create account" : "Sign in"}
      </button>
    </form>
  );
}

export function ErrorLine({ error, unauthorized }: { error: Error | null; unauthorized?: string }) {
  if (!error) return null;
  const message = error instanceof ApiError && error.status === 401 && unauthorized ? unauthorized : error.message;
  return (
    <p className="error" role="alert">
      {message.charAt(0).toUpperCase() + message.slice(1)}
    </p>
  );
}
