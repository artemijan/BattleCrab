import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useSearchParams } from "react-router-dom";

import { ApiError, api } from "../lib/api";
import { Alert, Spinner } from "../components/ui";
import { AuthShell } from "./Auth";

/**
 * Consume an email-verification link: `/verify-email?token=...`.
 *
 * Confirms the address a registration was made with, setting `is_verified`. It
 * never moves an account to a different address — the change-email flow was
 * removed, and the API refuses the two-address tokens it used to issue, so an
 * old link of that kind lands here as "invalid or expired".
 *
 * Deliberately works logged out: the link is usually opened from a mail client,
 * often in a different browser from the one that registered.
 */
export function VerifyEmail() {
  const queryClient = useQueryClient();
  const [params] = useSearchParams();
  const token = params.get("token") ?? "";

  const verify = useQuery({
    queryKey: ["verify-email", token],
    queryFn: async () => {
      await api.verifyEmail(token);
      // The cached account still says unverified (and may hold the old
      // address), which would leave the "confirm your email" banner up on a
      // page the user is about to navigate to.
      // Cancelled first: a session request still under way would be waited for
      // rather than made again, and it was answered before the confirmation.
      await queryClient.cancelQueries({ queryKey: ["me"] });
      await queryClient.invalidateQueries({ queryKey: ["me"] });
      // Must return something. The endpoint answers 204, so the client resolves
      // to `undefined` — which TanStack Query treats as a failed query, and the
      // page would report an error for a verification that actually succeeded.
      return true as const;
    },
    enabled: token.length > 0,
    // Fire exactly once. A bad token never becomes good, and a refetch would
    // spend a token that already succeeded — the second call always fails,
    // turning a success into an error on screen.
    retry: false,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    refetchOnMount: false,
    staleTime: Infinity,
    gcTime: 0,
  });

  const footer = (
    <>
      Go to{" "}
      <Link to="/account" className="font-semibold text-brand-600 dark:text-brand-300">
        your account
      </Link>
    </>
  );

  if (!token) {
    return (
      <AuthShell title="Confirm your email" subtitle="This link is incomplete." footer={footer}>
        <Alert kind="error">
          The link is missing its token. Copy the whole link from the email, or request a new one
          from your account page.
        </Alert>
      </AuthShell>
    );
  }

  return (
    <AuthShell
      title="Confirm your email"
      subtitle={verify.isPending ? "Checking your link…" : "Email verification"}
      footer={footer}
    >
      {verify.isPending && (
        <p className="flex items-center gap-3 text-sm text-(--text-muted)">
          <Spinner /> Confirming…
        </p>
      )}

      {verify.isSuccess && (
        <Alert kind="success">
          Your email address is confirmed. This is the address you sign in with.
        </Alert>
      )}

      {verify.isError && (
        <Alert kind="error">
          {verify.error instanceof ApiError && verify.error.code === "invalid_token"
            ? "This link has expired or has already been used. Request a new one from your account page."
            : "Something went wrong confirming your address. Try the link again in a moment."}
        </Alert>
      )}
    </AuthShell>
  );
}
