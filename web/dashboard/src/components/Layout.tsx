import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { Link, NavLink, useLocation, useNavigate } from "react-router-dom";

import markUrl from "../../assets/favicon.svg";
import { api, type Account } from "../lib/api";
import { GITHUB_ISSUES_URL, GITHUB_URL } from "../lib/links";
import { Button, cx } from "./ui";
import { ThemeToggle } from "./ThemeToggle";

function GitHubLink() {
  return (
    <a
      href={GITHUB_URL}
      target="_blank"
      rel="noreferrer noopener"
      title="Source on GitHub"
      className="group flex items-center gap-1.5 text-(--text-faint)
                 transition-colors hover:text-(--text)"
    >
      <svg
        aria-hidden
        viewBox="0 0 16 16"
        fill="currentColor"
        className="size-4 transition-transform duration-200 group-hover:-translate-y-0.5"
      >
        <path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z" />
      </svg>
      <span className="hidden sm:inline">Source</span>
    </a>
  );
}

function IssuesLink() {
  return (
    <a
      href={GITHUB_ISSUES_URL}
      target="_blank"
      rel="noreferrer noopener"
      title="Report a bug or suggest an improvement on GitHub"
      className="group flex items-center gap-1.5 text-(--text-faint)
                 transition-colors hover:text-(--text)"
    >
      <svg
        aria-hidden
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        className="size-4 transition-transform duration-200 group-hover:-translate-y-0.5"
      >
        <circle cx="12" cy="12" r="9" />
        <path d="M12 8v5M12 16.5v.01" />
      </svg>
      Report a bug
    </a>
  );
}

export function Background() {
  return (
    <div className="bg-field" aria-hidden>
      <span />
      <span />
      <span />
    </div>
  );
}

// The wordmark is whole or, below 340px, absent: never clipped.
function Brand() {
  return (
    // Without min-w-0 the nav is pushed out of a narrow header.
    <Link
      to="/"
      className="group flex min-w-0 items-center gap-2 sm:gap-2.5"
      aria-label="BattleCrab home"
    >
      {/* Animate only composited properties (`scale`, `opacity`): a repaint
          under the header's backdrop blur stalls frames for over 100ms, so the
          hover shadow is a separate layer faded in by opacity. */}
      <span
        className="relative shrink-0 transform-gpu transition-[scale] duration-500
                   ease-out-soft
                   group-hover:scale-[1.18]
                   group-active:scale-[1.06] group-active:duration-150"
      >
        <img
          src={markUrl}
          alt=""
          width={36}
          height={36}
          className="size-9 rounded-xl shadow-[0_8px_22px_-8px_rgba(0,87,183,0.9)]"
        />
        <span
          aria-hidden
          className="pointer-events-none absolute inset-0 rounded-xl
                     shadow-[0_14px_30px_-8px_rgba(0,87,183,1)] opacity-0
                     transition-opacity duration-500
                     ease-out-soft
                     group-hover:opacity-100"
        />
      </span>
      <span className="truncate text-base font-bold tracking-tight max-[339px]:hidden sm:text-lg">
        Battle<span className="text-brand-500 dark:text-brand-300">Crab</span>
      </span>
    </Link>
  );
}

export function Header({ account }: { account?: Account | null }) {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const location = useLocation();
  const [menuOpen, setMenuOpen] = useState(false);

  // biome-ignore lint/correctness/useExhaustiveDependencies: the path is not read in the body — it IS the trigger; any navigation closes the menu
  useEffect(() => setMenuOpen(false), [location.pathname]);

  useEffect(() => {
    if (!menuOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenuOpen(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [menuOpen]);

  const logout = useMutation({
    mutationFn: () => api.logout(),
    // onSettled, not onSuccess: log out locally even if the request fails.
    onSettled: () => {
      // Leave the guarded page before clearing the session. Without `flushSync`
      // a slow machine renders RequireAuth first, which redirects to /login.
      flushSync(() => navigate("/"));

      // Not `queryClient.clear()`: mounted observers would keep showing the old
      // session.
      queryClient.setQueryData(["me"], null);

      // Everything else belongs to the account and must not show to the next one.
      queryClient.removeQueries({ predicate: (query) => query.queryKey[0] !== "me" });
    },
  });

  return (
    <header className="sticky top-0 z-40 px-4 pt-4">
      <div
        className="glass glass-sheen mx-auto flex max-w-5xl items-center gap-2 rounded-2xl
                   px-3 py-2.5 sm:gap-3 sm:px-4 sm:py-3"
      >
        <Brand />

        <div className="ml-auto flex shrink-0 items-center gap-0.5 sm:gap-1">
          <nav className="hidden items-center gap-0.5 sm:flex sm:gap-1">
            <NavItem to="/download">Download</NavItem>
            <NavItem to="/changes">Changes</NavItem>
            {account ? (
              <>
                <NavItem to="/account">Account</NavItem>
                {account.isAdmin && <NavItem to="/admin">Admin</NavItem>}
                <span
                  className="mx-2 hidden max-w-[16ch] truncate text-sm text-(--text-muted) md:inline"
                  title={account.email ?? undefined}
                >
                  {account.email}
                </span>
                <Button
                  variant="ghost"
                  onClick={() => logout.mutate()}
                  loading={logout.isPending}
                  className="px-2.5 py-2 text-xs sm:px-3"
                >
                  Log out
                </Button>
              </>
            ) : (
              <>
                <NavItem to="/login">Log in</NavItem>
                <Link to="/register">
                  <Button className="px-3 py-2 text-xs sm:px-4">Create account</Button>
                </Link>
              </>
            )}
          </nav>

          <ThemeToggle />

          <button
            type="button"
            onClick={() => setMenuOpen((open) => !open)}
            aria-expanded={menuOpen}
            aria-label={menuOpen ? "Close menu" : "Open menu"}
            className="grid size-9 place-items-center rounded-lg text-(--text-muted)
                       transition-colors hover:text-(--text) sm:hidden"
          >
            <svg
              viewBox="0 0 24 24"
              className="size-5"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
            >
              {menuOpen ? <path d="M6 6l12 12M18 6L6 18" /> : <path d="M4 7h16M4 12h16M4 17h16" />}
            </svg>
          </button>
        </div>
      </div>

      {menuOpen && (
        <>
          {/* `touch-manipulation`: iOS Safari delays a tap on a div without it. */}
          <div
            aria-hidden
            onClick={() => setMenuOpen(false)}
            className="fixed inset-0 touch-manipulation bg-black/25 sm:hidden"
          />
          <div className="absolute inset-x-4 top-full z-50 mt-2 sm:hidden">
            <nav
              aria-label="Mobile navigation"
              className="glass mx-auto flex max-w-5xl flex-col gap-0.5 rounded-2xl p-2"
            >
              <MenuItem to="/download">Download</MenuItem>
              <MenuItem to="/changes">Changes</MenuItem>
              {account ? (
                <>
                  <span
                    className="truncate px-3 pb-1.5 pt-2 text-xs text-(--text-faint)"
                    title={account.email ?? undefined}
                  >
                    {account.email}
                  </span>
                  <MenuItem to="/account">Account</MenuItem>
                  {account.isAdmin && <MenuItem to="/admin">Admin</MenuItem>}
                  <button
                    type="button"
                    onClick={() => logout.mutate()}
                    disabled={logout.isPending}
                    className="rounded-lg px-3 py-2.5 text-left text-sm font-medium
                               text-(--text-muted) transition-colors
                               hover:bg-(--surface-strong) hover:text-(--text)"
                  >
                    Log out
                  </button>
                </>
              ) : (
                <>
                  <MenuItem to="/login">Log in</MenuItem>
                  <MenuItem to="/register">Create account</MenuItem>
                </>
              )}
            </nav>
          </div>
        </>
      )}
    </header>
  );
}

function MenuItem({ to, children }: { to: string; children: ReactNode }) {
  return (
    <NavLink
      to={to}
      className={({ isActive }) =>
        cx(
          "rounded-lg px-3 py-2.5 text-sm font-medium transition-colors",
          isActive
            ? "aura text-brand-600 dark:text-brand-100"
            : "text-(--text-muted) hover:bg-(--surface-strong) hover:text-(--text)",
        )
      }
    >
      {children}
    </NavLink>
  );
}

function NavItem({ to, children }: { to: string; children: ReactNode }) {
  return (
    <NavLink
      to={to}
      className={({ isActive }) =>
        cx(
          "rounded-lg p-2 text-sm font-medium transition-[color,background-color,box-shadow] duration-200 sm:px-3",
          isActive
            ? "aura text-brand-600 dark:text-brand-100"
            : "text-(--text-muted) hover:bg-(--surface-strong) hover:text-(--text)",
        )
      }
    >
      {children}
    </NavLink>
  );
}

export function Footer() {
  const status = useQuery({
    queryKey: ["status"],
    queryFn: api.status,
    refetchInterval: 30_000,
    retry: false,
  });

  return (
    <footer className="mx-auto mt-10 w-full max-w-5xl px-4 pb-6 sm:mt-12 sm:pb-8">
      <div className="glass glass-sheen flex flex-wrap items-center gap-x-6 gap-y-2 rounded-2xl px-5 py-4 text-sm">
        <span className="flex items-center gap-2">
          <span
            className={cx(
              "size-2 rounded-full",
              status.data?.online ? "bg-emerald-400" : "bg-(--text-faint)",
            )}
            aria-hidden
          />
          <span className="text-(--text-muted)">
            {status.isPending
              ? "Checking server…"
              : status.data?.online
                ? `Server online — ${status.data.playersOnline} playing`
                : "Server status unavailable"}
          </span>
        </span>
        <span className="ml-auto flex flex-wrap items-center gap-x-4 gap-y-1.5">
          <span className="text-(--text-faint)">Custom Lineage II · Salvation</span>
          <IssuesLink />
          <GitHubLink />
        </span>
      </div>
    </footer>
  );
}

// The header must be inside the `min-h-dvh` column: as a sibling above it,
// every page scrolls by the header's height.
export function Page({ account, children }: { account?: Account | null; children: ReactNode }) {
  return (
    <div className="flex min-h-dvh flex-col">
      <Background />
      <Header account={account} />
      <main className="mx-auto w-full max-w-5xl flex-1 px-4 pt-6 sm:pt-8">{children}</main>
      <Footer />
    </div>
  );
}
