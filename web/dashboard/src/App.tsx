import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { BrowserRouter, Navigate, Route, Routes, useLocation } from "react-router-dom";

import { Page } from "./components/Layout";
import { Spinner } from "./components/ui";
import { ApiError } from "./lib/api";
import { useAccount } from "./lib/session";
import { ThemeProvider } from "./lib/theme";
import { AccountPage } from "./pages/AccountPage";
import { AdminAccountDetail, AdminAccounts } from "./pages/Admin";
import { Audit } from "./pages/Audit";
import { Logs } from "./pages/Logs";
import { Monitoring } from "./pages/Monitoring";
import { Login, Register } from "./pages/Auth";
import { ForgotPassword, ResetPassword } from "./pages/PasswordReset";
import { VerifyEmail } from "./pages/VerifyEmail";
import { Landing } from "./pages/Landing";
import { Download } from "./pages/Download";
import { Changes } from "./pages/Changes";
import { SkillCatalogue } from "./pages/SkillCatalogue";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      refetchOnWindowFocus: false,
      // A 401 means the session is gone; retrying just delays the redirect.
      // `unavailable` is a feature switched off in the server's config, which
      // no retry will change — retrying only delays saying so.
      retry: (failureCount, error) =>
        !(error instanceof ApiError && (error.status === 401 || error.code === "unavailable")) &&
        failureCount < 2,
    },
  },
});

function RequireAuth({ children }: { children: ReactNode }) {
  const account = useAccount();
  const location = useLocation();

  if (account.isPending) {
    return (
      <div className="grid place-items-center py-24 text-(--text-muted)">
        <Spinner className="size-6" />
      </div>
    );
  }
  if (!account.data) {
    return <Navigate to="/login" replace state={{ from: location.pathname }} />;
  }
  return <>{children}</>;
}

/**
 * Gates the /admin routes on `isAdmin`. UX only — every /admin API call is
 * re-checked server-side, so this hides pages that could only render errors.
 * A signed-in non-admin lands on /account rather than a 403 dead end.
 */
function RequireAdmin({ children }: { children: ReactNode }) {
  const account = useAccount();

  if (account.isPending) {
    return (
      <div className="grid place-items-center py-24 text-(--text-muted)">
        <Spinner className="size-6" />
      </div>
    );
  }
  if (!account.data) {
    return <Navigate to="/login" replace />;
  }
  if (!account.data.isAdmin) {
    return <Navigate to="/account" replace />;
  }
  return <>{children}</>;
}

/** Keeps logged-in users off the login/register pages. */
function RedirectIfAuthed({ children }: { children: ReactNode }) {
  const account = useAccount();
  if (account.data) return <Navigate to="/account" replace />;
  return <>{children}</>;
}

function Shell() {
  const account = useAccount();

  return (
    <Page account={account.data}>
      <Routes>
        <Route path="/" element={<Landing />} />
        <Route path="/download" element={<Download />} />
        <Route path="/changes" element={<Changes />} />
        <Route path="/changes/skills" element={<SkillCatalogue />} />
        <Route
          path="/login"
          element={
            <RedirectIfAuthed>
              <Login />
            </RedirectIfAuthed>
          }
        />
        <Route
          path="/register"
          element={
            <RedirectIfAuthed>
              <Register />
            </RedirectIfAuthed>
          }
        />
        {/* Token-bearing links from email. Deliberately NOT wrapped in
            RedirectIfAuthed: they are opened from an inbox, sometimes while
            already signed in, and bouncing to /account would swallow the
            token. */}
        <Route path="/forgot-password" element={<ForgotPassword />} />
        <Route path="/reset-password" element={<ResetPassword />} />
        <Route path="/verify-email" element={<VerifyEmail />} />
        <Route
          path="/account"
          element={
            <RequireAuth>
              <AccountPage />
            </RequireAuth>
          }
        />
        <Route
          path="/admin"
          element={
            <RequireAdmin>
              <AdminAccounts />
            </RequireAdmin>
          }
        />
        <Route
          path="/admin/accounts/:email"
          element={
            <RequireAdmin>
              <AdminAccountDetail />
            </RequireAdmin>
          }
        />
        <Route
          path="/admin/monitor"
          element={
            <RequireAdmin>
              <Monitoring />
            </RequireAdmin>
          }
        />
        <Route
          path="/admin/audit"
          element={
            <RequireAdmin>
              <Audit />
            </RequireAdmin>
          }
        />
        <Route
          path="/admin/logs"
          element={
            <RequireAdmin>
              <Logs />
            </RequireAdmin>
          }
        />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Routes>
    </Page>
  );
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <ThemeProvider>
        {/* A page change is an ordinary update, not a low-priority one: logging
            out relies on it being done before the session is cleared. */}
        <BrowserRouter useTransitions={false}>
          <Shell />
        </BrowserRouter>
      </ThemeProvider>
    </QueryClientProvider>
  );
}
