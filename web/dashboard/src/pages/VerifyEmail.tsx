import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useSearchParams } from "react-router-dom";

import { ApiError, api } from "../lib/api";
import { Alert, Spinner } from "../components/ui";
import { AuthShell } from "./Auth";

export function VerifyEmail() {
  const queryClient = useQueryClient();
  const [params] = useSearchParams();
  const token = params.get("token") ?? "";

  const verify = useQuery({
    queryKey: ["verify-email", token],
    queryFn: async () => {
      await api.verifyEmail(token);
      // Cancelled first: a session request under way may have been answered
      // before the confirmation, and would be reused.
      await queryClient.cancelQueries({ queryKey: ["me"] });
      await queryClient.invalidateQueries({ queryKey: ["me"] });
      // TanStack Query treats `undefined`, which a 204 gives, as a failure.
      return true as const;
    },
    enabled: token.length > 0,
    // Fire once: the token is single-use, so a refetch turns success into error.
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
