import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState, type SubmitEvent } from "react";

import { ApiError, api, type Character } from "../lib/api";
import { CharacterItemsDialog } from "../components/CharacterItemsDialog";
import { Alert, Button, Field, Panel, Spinner, cx } from "../components/ui";

const RACES = ["Human", "Elf", "Dark Elf", "Orc", "Dwarf", "Kamael", "Ertheia"] as const;

function raceName(race: number): string {
  return RACES[race] ?? "Unknown";
}

function playtime(seconds: number): string {
  const hours = Math.floor(seconds / 3600);
  if (hours < 1) return "< 1h played";
  if (hours < 24) return `${hours}h played`;
  return `${Math.floor(hours / 24)}d ${hours % 24}h played`;
}

export function AccountPage() {
  return (
    <div className="space-y-5 pb-6">
      <section className="animate-rise">
        <h1 className="text-3xl font-black tracking-tight">Your account</h1>
        <p className="mt-1.5 text-(--text-muted)">
          Manage your game accounts, characters and credentials.
        </p>
      </section>

      <UnverifiedEmailBanner />

      <GameAccountsSection />

      <section>
        <ChangePasswordCard />
      </section>
    </div>
  );
}

// The collapsed logins are stored, not the expanded ones, so new accounts start
// open.
const COLLAPSED_KEY = "battlecrab:collapsed-game-accounts";

function readCollapsed(): Set<string> {
  try {
    const raw = localStorage.getItem(COLLAPSED_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return new Set(Array.isArray(parsed) ? parsed.filter((v) => typeof v === "string") : []);
  } catch {
    // Private-mode Safari throws on access, and malformed JSON throws here.
    return new Set();
  }
}

function useCollapsedAccounts() {
  const [collapsed, setCollapsed] = useState<Set<string>>(readCollapsed);

  const toggle = (login: string) => {
    const next = new Set(collapsed);
    if (next.has(login)) next.delete(login);
    else next.add(login);
    setCollapsed(next);
    try {
      localStorage.setItem(COLLAPSED_KEY, JSON.stringify([...next]));
    } catch {
      // Storage unavailable or full.
    }
  };

  return [collapsed, toggle] as const;
}

function GameAccountsSection() {
  const me = useQuery({ queryKey: ["me"], queryFn: api.me });
  const gameAccounts = useQuery({ queryKey: ["gameAccounts"], queryFn: api.gameAccounts });
  const characters = useQuery({ queryKey: ["characters"], queryFn: api.characters });
  const [collapsed, toggleCollapsed] = useCollapsedAccounts();

  const isPending = gameAccounts.isPending || characters.isPending;
  const isError = gameAccounts.isError || characters.isError;

  const charactersByAccount = new Map<string, Character[]>();
  for (const character of characters.data ?? []) {
    const existing = charactersByAccount.get(character.accountName);
    if (existing) existing.push(character);
    else charactersByAccount.set(character.accountName, [character]);
  }

  return (
    <section>
      <div className="mb-3 flex items-end justify-between gap-3">
        <div>
          <h2 className="text-sm font-semibold uppercase tracking-wide text-(--text-faint)">
            Game accounts
          </h2>
          <p className="mt-1 text-sm text-(--text-muted)">
            These are the usernames you log into the game client with.
          </p>
        </div>
      </div>

      {isPending ? (
        <Panel className="flex items-center gap-3 p-6 text-sm text-(--text-muted)">
          <Spinner /> Loading your game accounts…
        </Panel>
      ) : isError ? (
        <Alert kind="error">Couldn't load your game accounts. Try refreshing.</Alert>
      ) : (
        <div className="stagger space-y-3">
          {gameAccounts.data!.length === 0 ? (
            <Panel className="p-8 text-center">
              <p className="font-medium">No game accounts yet</p>
              <p className="mt-1.5 text-sm text-(--text-muted)">
                Create one below, then use it to log into the game client. Your characters will
                appear here.
              </p>
            </Panel>
          ) : (
            gameAccounts.data!.map((login) => (
              <GameAccountPanel
                key={login}
                login={login}
                characters={charactersByAccount.get(login) ?? []}
                expanded={!collapsed.has(login)}
                onToggle={() => toggleCollapsed(login)}
              />
            ))
          )}

          <CreateGameAccountCard
            isVerified={me.data?.isVerified ?? false}
            count={gameAccounts.data!.length}
          />
        </div>
      )}
    </section>
  );
}

function Chevron({ expanded }: { expanded: boolean }) {
  return (
    <svg
      viewBox="0 0 20 20"
      aria-hidden
      className={cx(
        "size-4 shrink-0 text-(--text-faint) transition-transform duration-200",
        expanded && "rotate-180",
      )}
    >
      <path
        d="M5 7.5 10 12.5 15 7.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function GameAccountPanel({
  login,
  characters,
  expanded,
  onToggle,
}: {
  login: string;
  characters: Character[];
  expanded: boolean;
  onToggle: () => void;
}) {
  const collapsible = characters.length > 0;
  const showsContent = expanded || !collapsible;
  const listId = `game-account-${login}`;

  const summary = (
    <>
      <div className="flex min-w-0 items-center gap-2.5">
        <span
          className="grid size-8 shrink-0 place-items-center rounded-lg bg-brand-500/12 text-xs font-black
                     text-brand-600 ring-1 ring-brand-500/20 dark:text-brand-200"
          aria-hidden
        >
          {login.charAt(0).toUpperCase()}
        </span>
        <p className="truncate font-semibold">{login}</p>
      </div>
      <div className="flex items-center gap-2">
        <p className="text-xs text-(--text-faint)">
          {characters.length === 0
            ? "No characters"
            : `${characters.length} character${characters.length === 1 ? "" : "s"}`}
        </p>
        {collapsible && <Chevron expanded={expanded} />}
      </div>
    </>
  );

  const headerClass = cx(
    "flex w-full flex-wrap items-center justify-between gap-2 border-b px-5 py-3.5 text-left",
    "transition-colors duration-300",
    showsContent ? "border-(--surface-border)" : "border-transparent",
  );

  return (
    <Panel className="overflow-hidden">
      {collapsible ? (
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={expanded}
          aria-controls={listId}
          className={cx(headerClass, "hover:bg-(--surface-strong)")}
        >
          {summary}
        </button>
      ) : (
        <div className={headerClass}>{summary}</div>
      )}

      {characters.length === 0 ? (
        <p className="p-5  text-sm text-(--text-muted)">
          Log into the game client as <span className="font-medium">{login}</span> to create your
          first character.
        </p>
      ) : (
        /* Grid rows 0fr to 1fr animates to the content's own height. The list
         * stays mounted, so `inert` hides it from focus and screen readers. */
        <div
          id={listId}
          inert={!expanded}
          className={cx(
            "grid transition-[grid-template-rows] duration-300 ease-out-soft",
            expanded ? "grid-rows-[1fr]" : "grid-rows-[0fr]",
          )}
        >
          {/* Both classes are needed: a grid item's min-height is auto, so the
              row would not shrink. */}
          <ul className="min-h-0 overflow-hidden divide-y divide-(--surface-border)">
            {characters.map((character) => (
              <CharacterRow key={character.name} character={character} />
            ))}
          </ul>
        </div>
      )}
    </Panel>
  );
}

function CharacterRow({ character }: { character: Character }) {
  const [itemsOpen, setItemsOpen] = useState(false);

  return (
    <li>
      <button
        type="button"
        onClick={() => setItemsOpen(true)}
        className="group flex w-full items-center gap-4 px-5 py-3.5 text-left transition-colors
                   hover:bg-(--surface-strong)"
      >
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <p className="truncate font-medium">{character.name}</p>
            {character.online && (
              <span
                className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5
                           text-[11px] font-medium text-emerald-600 dark:text-emerald-300"
              >
                <span className="size-1.5 rounded-full bg-emerald-400" aria-hidden />
                Online
              </span>
            )}
          </div>
          <p className="mt-0.5 truncate text-sm text-(--text-muted)">
            Level {character.level} · {raceName(character.race)} · {playtime(character.onlineTime)}
          </p>
        </div>
        <span
          className="shrink-0 text-xs text-(--text-faint) opacity-0 transition-opacity
                     group-hover:opacity-100 group-focus-visible:opacity-100"
          aria-hidden
        >
          Items ›
        </span>
      </button>

      {itemsOpen && (
        <CharacterItemsDialog name={character.name} onClose={() => setItemsOpen(false)} />
      )}
    </li>
  );
}

function CreateGameAccountCard({ isVerified, count }: { isVerified: boolean; count: number }) {
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(false);
  const [login, setLogin] = useState("");
  const [password, setPassword] = useState("");

  const submit = useMutation({
    mutationFn: () => api.createGameAccount(login, password),
    onSuccess: () => {
      setLogin("");
      setPassword("");
      setOpen(false);
      queryClient.invalidateQueries({ queryKey: ["gameAccounts"] });
      queryClient.invalidateQueries({ queryKey: ["characters"] });
    },
  });

  const onSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    submit.mutate();
  };

  if (!isVerified) {
    return (
      <Panel className="p-6">
        <h3 className="font-semibold">Create a game account</h3>
        <p className="mt-1.5 text-sm text-(--text-muted)">
          Confirm your email address first — it's the only record of which game accounts are yours,
          and the only way to recover them.
        </p>
      </Panel>
    );
  }

  if (!open) {
    return (
      <Panel className="flex flex-wrap items-center justify-between gap-3 p-5">
        <div>
          <h3 className="font-semibold">Create a game account</h3>
          <p className="mt-0.5 text-sm text-(--text-muted)">
            {count === 0
              ? "You'll need one to log into the game."
              : "Add another username for the game client."}
          </p>
        </div>
        {submit.isSuccess && <Alert kind="success">Game account created.</Alert>}
        <Button type="button" onClick={() => setOpen(true)}>
          New game account
        </Button>
      </Panel>
    );
  }

  return (
    <Panel className="animate-rise p-6">
      <h3 className="font-semibold">Create a game account</h3>
      <p className="mt-1 text-sm text-(--text-muted)">
        This username and password are what you type into the game client — they're separate from
        the ones you sign in here with.
      </p>

      <form onSubmit={onSubmit} className="mt-4 flex flex-col gap-3.5">
        {submit.isError && <Alert kind="error">{createErrorMessage(submit.error)}</Alert>}

        <Field
          label="Username"
          value={login}
          onChange={(e) => setLogin(e.target.value)}
          hint="4–45 letters and digits. It can't be changed later."
          autoComplete="off"
          required
        />
        <Field
          label="Password"
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          hint="At least 8 characters."
          autoComplete="new-password"
          required
        />

        <div className="flex gap-2">
          <Button type="submit" loading={submit.isPending}>
            Create account
          </Button>
          <Button type="button" variant="ghost" onClick={() => setOpen(false)}>
            Cancel
          </Button>
        </div>
      </form>
    </Panel>
  );
}

function createErrorMessage(error: unknown): string {
  if (!(error instanceof ApiError)) return "Something went wrong.";
  switch (error.code) {
    case "login_taken":
      return "That username is already taken. Try another.";
    case "email_not_verified":
      return "Confirm your email address before creating game accounts.";
    // The server's message names the limit or rule.
    default:
      return error.message;
  }
}

function UnverifiedEmailBanner() {
  const me = useQuery({ queryKey: ["me"], queryFn: api.me });
  const resend = useMutation({ mutationFn: api.resendVerification });

  if (!me.data || me.data.isVerified) return null;

  return (
    <Alert kind="error">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <span>
          Confirm {me.data.email} to secure your account — without it you can't reset your password.
        </span>
        {resend.isError && (
          <span className="text-sm font-medium">
            {resend.error instanceof ApiError && resend.error.code === "rate_limited"
              ? "Too many links sent. Try again in an hour."
              : "The link could not be sent. Try again."}
          </span>
        )}
        {resend.isSuccess ? (
          <span className="text-sm font-medium">Sent — check your inbox.</span>
        ) : (
          <Button
            type="button"
            variant="secondary"
            loading={resend.isPending}
            onClick={() => resend.mutate()}
          >
            Resend link
          </Button>
        )}
      </div>
    </Alert>
  );
}

function ChangePasswordCard() {
  const queryClient = useQueryClient();
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");

  const submit = useMutation({
    mutationFn: () => api.changePassword(current, next),
    onSuccess: () => {
      setCurrent("");
      setNext("");
      // All other sessions are now dead: check that this one survived.
      queryClient.invalidateQueries({ queryKey: ["me"] });
    },
  });

  const onSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    submit.mutate();
  };

  return (
    <Panel className="animate-rise p-6">
      <h2 className="font-semibold">Change password</h2>
      <p className="mt-1 text-sm text-(--text-muted)">
        This changes your game password too — and signs out every other device.
      </p>

      <form onSubmit={onSubmit} className="mt-4 flex flex-col gap-3.5">
        {submit.isError && (
          <Alert kind="error">
            {submit.error instanceof ApiError && submit.error.code === "invalid_credentials"
              ? "Your current password isn't right."
              : submit.error instanceof ApiError
                ? submit.error.message
                : "Something went wrong."}
          </Alert>
        )}
        {submit.isSuccess && <Alert kind="success">Password updated.</Alert>}

        <Field
          label="Current password"
          type="password"
          value={current}
          onChange={(e) => setCurrent(e.target.value)}
          autoComplete="current-password"
          required
        />
        <Field
          label="New password"
          type="password"
          value={next}
          onChange={(e) => setNext(e.target.value)}
          hint="At least 8 characters."
          autoComplete="new-password"
          required
        />
        <Button type="submit" variant="secondary" loading={submit.isPending} className="self-start">
          Update password
        </Button>
      </form>
    </Panel>
  );
}
