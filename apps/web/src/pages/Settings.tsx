import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, type ReactNode, useState } from "react";
import { NavLink, Route, Routes } from "react-router";
import { type Account, accountsQuery, admin, auth, type ServerSettings, serverSettingsQuery } from "../api";
import { langName } from "../format";
import { ErrorLine, useSubtitlePrefs, useUser } from "../session";

const LANGUAGES = ["fr", "en", "ko", "it", "es", "de", "ja"];

const SECTIONS = [
  { to: "/settings", title: "You", about: "Subtitles, TV, password, sign out", adminOnly: false },
  { to: "/settings/server", title: "Server", about: "Library source and API keys", adminOnly: true },
  { to: "/settings/accounts", title: "Accounts", about: "Who can use Flux, and as what", adminOnly: true },
];

/** Personal settings for everyone; server and account management for admins. */
export default function Settings() {
  const user = useUser();
  return (
    <section className="settings">
      <title>Settings · Flux</title>
      <nav className="settings-nav" aria-label="Settings">
        {SECTIONS.filter((section) => user.admin || !section.adminOnly).map(({ to, title, about }) => (
          <NavLink key={to} to={to} end>
            <strong>{title}</strong>
            <small>{about}</small>
          </NavLink>
        ))}
      </nav>
      <div className="settings-body">
        <Routes>
          <Route index element={<You />} />
          {user.admin && <Route path="server" element={<Server />} />}
          {user.admin && <Route path="accounts" element={<Accounts />} />}
        </Routes>
      </div>
    </section>
  );
}

function Card({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="card">
      <h2>{title}</h2>
      {children}
    </div>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the control is passed in as children
    <label>
      {label}
      {children}
      {hint && <small>{hint}</small>}
    </label>
  );
}

/** A form's submit button with its outcome next to it. */
function Submit({
  label,
  state,
}: {
  label: string;
  state: { isPending: boolean; isSuccess: boolean; error: Error | null };
}) {
  return (
    <p className="actions">
      <button type="submit" className="button button-primary" disabled={state.isPending}>
        {label}
      </button>
      {state.isSuccess && <span className="muted">Saved.</span>}
      <ErrorLine error={state.error} />
    </p>
  );
}

// --- You ------------------------------------------------------------------------

function You() {
  const user = useUser();
  const queryClient = useQueryClient();
  const [prefs, setPrefs] = useSubtitlePrefs();
  const signOut = useMutation({ mutationFn: auth.signOut, onSuccess: () => queryClient.invalidateQueries() });

  const language = (label: string, key: "main" | "second") => (
    <Field label={label}>
      <select value={prefs[key] ?? ""} onChange={(e) => setPrefs({ ...prefs, [key]: e.target.value || null })}>
        <option value="">Off</option>
        {LANGUAGES.map((code) => (
          <option key={code} value={code}>
            {langName(code)}
          </option>
        ))}
      </select>
    </Field>
  );

  return (
    <>
      <Card title="Subtitles">
        <p className="muted">
          Used on every film that has these languages, on all your devices. A film spoken in your main language plays
          without them.
        </p>
        {language("Main line", "main")}
        {language("Second line", "second")}
        <Field label="Size">
          <select
            value={prefs.size}
            onChange={(e) => setPrefs({ ...prefs, size: e.target.value as typeof prefs.size })}
          >
            <option value="S">Small</option>
            <option value="M">Medium</option>
            <option value="L">Large</option>
          </select>
        </Field>
      </Card>
      <DeviceCard />
      <PasswordCard />
      <Card title={`Signed in as ${user.name}`}>
        <p className="actions">
          <button type="button" className="button" onClick={() => signOut.mutate()}>
            Sign out
          </button>
        </p>
      </Card>
    </>
  );
}

/** Signs in a television: it shows a code, and it is typed here. */
function DeviceCard() {
  const [code, setCode] = useState("");
  const connect = useMutation({ mutationFn: () => auth.connectDevice(code), onSuccess: () => setCode("") });
  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    connect.mutate();
  };
  return (
    <Card title="Connect a TV">
      <p className="muted">Open Flux on the television and type the code it shows. It signs in as you.</p>
      <form onSubmit={onSubmit}>
        <Field label="Code">
          <input
            className="code"
            value={code}
            onChange={(e) => setCode(e.target.value.replace(/\D/g, "").slice(0, 6))}
            inputMode="numeric"
            autoComplete="one-time-code"
            pattern="\d{6}"
            placeholder="000000"
            required
          />
        </Field>
        <p className="actions">
          <button type="submit" className="button button-primary" disabled={connect.isPending}>
            Connect
          </button>
          {connect.isSuccess && <span className="muted">Connected. The television is signing in.</span>}
          <ErrorLine error={connect.error} />
        </p>
      </form>
    </Card>
  );
}

function PasswordCard() {
  const user = useUser();
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const change = useMutation({
    mutationFn: () => auth.changePassword(current, next),
    onSuccess: () => {
      setCurrent("");
      setNext("");
    },
  });
  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    change.mutate();
  };
  return (
    <Card title="Password">
      <form onSubmit={onSubmit}>
        {/* Tells password managers whose password this form changes. */}
        <input type="text" autoComplete="username" value={user.name} readOnly hidden />
        <Field label="Current password">
          <input
            type="password"
            value={current}
            onChange={(e) => setCurrent(e.target.value)}
            autoComplete="current-password"
            required
          />
        </Field>
        <Field label="New password" hint="At least 8 characters. Your other devices will be signed out.">
          <input
            type="password"
            value={next}
            onChange={(e) => setNext(e.target.value)}
            autoComplete="new-password"
            minLength={8}
            required
          />
        </Field>
        <Submit label="Change password" state={change} />
      </form>
    </Card>
  );
}

// --- Server ---------------------------------------------------------------------

function Server() {
  const { data } = useQuery(serverSettingsQuery);
  if (!data) return null;
  return <ServerForm saved={data} />;
}

function ServerForm({ saved }: { saved: ServerSettings }) {
  const queryClient = useQueryClient();
  const [form, setForm] = useState({ ...saved, radarrKey: "", sonarrKey: "", tmdbKey: "" });
  const set = (patch: Partial<typeof form>) => setForm({ ...form, ...patch });
  const save = useMutation({
    mutationFn: () =>
      admin.saveSettings({
        radarrUrl: form.radarrUrl,
        sonarrUrl: form.sonarrUrl,
        pathFrom: form.pathFrom,
        pathTo: form.pathTo,
        // A key field left empty keeps the saved key.
        radarrKey: form.radarrKey || undefined,
        sonarrKey: form.sonarrKey || undefined,
        tmdbKey: form.tmdbKey || undefined,
      }),
    onSuccess: () => {
      set({ radarrKey: "", sonarrKey: "", tmdbKey: "" });
      return queryClient.invalidateQueries();
    },
  });
  const sync = useMutation({ mutationFn: admin.sync });
  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    save.mutate();
  };
  const keyHint = (isSet: boolean) => (isSet ? "A key is saved. Type a new one to replace it." : "No key saved yet.");

  return (
    <>
      <Card title="Library">
        <form onSubmit={onSubmit}>
          <p className="muted">Flux reads films from Radarr and shows from Sonarr: files, artwork and metadata.</p>
          <Field label="Radarr address">
            <input
              type="url"
              value={form.radarrUrl}
              onChange={(e) => set({ radarrUrl: e.target.value })}
              placeholder="http://localhost:7878"
            />
          </Field>
          <Field label="Radarr API key" hint={keyHint(saved.radarrKeySet)}>
            <input
              type="password"
              value={form.radarrKey}
              onChange={(e) => set({ radarrKey: e.target.value })}
              autoComplete="off"
            />
          </Field>
          <Field label="Sonarr address">
            <input
              type="url"
              value={form.sonarrUrl}
              onChange={(e) => set({ sonarrUrl: e.target.value })}
              placeholder="http://localhost:8989"
            />
          </Field>
          <Field label="Sonarr API key" hint={keyHint(saved.sonarrKeySet)}>
            <input
              type="password"
              value={form.sonarrKey}
              onChange={(e) => set({ sonarrKey: e.target.value })}
              autoComplete="off"
            />
          </Field>
          <Field label="TMDB API key" hint={`Adds the title logos of films. ${keyHint(saved.tmdbKeySet)}`}>
            <input
              type="password"
              value={form.tmdbKey}
              onChange={(e) => set({ tmdbKey: e.target.value })}
              autoComplete="off"
            />
          </Field>
          <Field
            label="Folder as Radarr and Sonarr see it"
            hint="Only when they and Flux see the files under different folders."
          >
            <input value={form.pathFrom} onChange={(e) => set({ pathFrom: e.target.value })} placeholder="/media/" />
          </Field>
          <Field label="Same folder as Flux sees it">
            <input
              value={form.pathTo}
              onChange={(e) => set({ pathTo: e.target.value })}
              placeholder="/mnt/user/media/"
            />
          </Field>
          <Submit label="Save" state={save} />
        </form>
      </Card>
      <Card title="Sync">
        <p className="muted">Flux checks Radarr and Sonarr every 15 minutes.</p>
        <p className="actions">
          <button type="button" className="button" onClick={() => sync.mutate()}>
            Sync now
          </button>
          {sync.isSuccess && <span className="muted">Started.</span>}
        </p>
      </Card>
    </>
  );
}

// --- Accounts -------------------------------------------------------------------

function Accounts() {
  const me = useUser();
  const queryClient = useQueryClient();
  const accounts = useQuery(accountsQuery).data ?? [];
  const refresh = () => queryClient.invalidateQueries(accountsQuery);
  const change = useMutation({
    mutationFn: ({ id, ...patch }: { id: number; admin?: boolean; disabled?: boolean; password?: string }) =>
      admin.updateAccount(id, patch),
    onSuccess: refresh,
  });
  const remove = useMutation({ mutationFn: admin.deleteAccount, onSuccess: refresh });

  const resetPassword = (account: Account) => {
    const password = window.prompt(`New password for ${account.name} (at least 8 characters)`);
    if (password) change.mutate({ id: account.id, password });
  };

  return (
    <>
      <Card title="Accounts">
        <table className="accounts">
          <thead>
            <tr>
              <th>Name</th>
              <th>Role</th>
              <th>Status</th>
              <th>
                <span className="sr-only">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {accounts.map((account) => (
              <tr key={account.id}>
                <td>
                  <strong>{account.name}</strong>
                  {account.id === me.id && <small> (you)</small>}
                </td>
                <td>
                  <select
                    aria-label={`Role of ${account.name}`}
                    value={account.admin ? "admin" : "member"}
                    onChange={(e) => change.mutate({ id: account.id, admin: e.target.value === "admin" })}
                  >
                    <option value="admin">Admin</option>
                    <option value="member">Member</option>
                  </select>
                </td>
                <td>
                  <select
                    aria-label={`Status of ${account.name}`}
                    value={account.disabled ? "disabled" : "active"}
                    onChange={(e) => change.mutate({ id: account.id, disabled: e.target.value === "disabled" })}
                  >
                    <option value="active">Active</option>
                    <option value="disabled">Disabled</option>
                  </select>
                </td>
                <td className="row-actions">
                  <button type="button" className="link" onClick={() => resetPassword(account)}>
                    New password
                  </button>
                  {account.id !== me.id && (
                    <button
                      type="button"
                      className="link link-danger"
                      onClick={() =>
                        window.confirm(`Delete ${account.name} and their watch history?`) && remove.mutate(account.id)
                      }
                    >
                      Delete
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <ErrorLine error={change.error ?? remove.error} />
      </Card>
      <NewAccount onCreated={refresh} />
    </>
  );
}

function NewAccount({ onCreated }: { onCreated: () => void }) {
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [isAdmin, setIsAdmin] = useState(false);
  const create = useMutation({
    mutationFn: () => admin.createAccount({ name, password, admin: isAdmin }),
    onSuccess: () => {
      setName("");
      setPassword("");
      onCreated();
    },
  });
  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    create.mutate();
  };
  return (
    <Card title="Add an account">
      <form onSubmit={onSubmit}>
        <Field label="Name">
          <input value={name} onChange={(e) => setName(e.target.value)} autoComplete="off" required />
        </Field>
        <Field label="Password" hint="At least 8 characters. They can change it afterwards.">
          <input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="new-password"
            minLength={8}
            required
          />
        </Field>
        <label className="check">
          <input type="checkbox" checked={isAdmin} onChange={(e) => setIsAdmin(e.target.checked)} />
          Admin: can change server settings and manage accounts
        </label>
        <Submit label="Add account" state={create} />
      </form>
    </Card>
  );
}
