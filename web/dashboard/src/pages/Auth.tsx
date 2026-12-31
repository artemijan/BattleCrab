import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRef, useState, type SubmitEvent } from "react";
import { Link, useNavigate } from "react-router-dom";

import { ApiError, api, type Account } from "../lib/api";
import { Captcha, type CaptchaHandle } from "../components/Captcha";
import { Alert, Button, Field, Panel } from "../components/ui";

export function AuthShell({
  title,
  subtitle,
  children,
  footer,
}: {
  title: string;
  subtitle: string;
  children: React.ReactNode;
  footer: React.ReactNode;
}) {
  return (
    // Tight spacing: the register form must fit an 800px-high viewport.
    <div className="mx-auto max-w-md py-4 sm:py-6">
      <Panel strong className="animate-rise p-6 sm:p-7">
        <h1 className="text-2xl font-bold tracking-tight">{title}</h1>
        <p className="mt-1.5 text-sm text-(--text-muted)">{subtitle}</p>
        <div className="mt-5">{children}</div>
      </Panel>
      <p className="mt-4 text-center text-sm text-(--text-muted)">{footer}</p>
    </div>
  );
}

export function messageFor(error: unknown): string {
  if (error instanceof ApiError) {
    switch (error.code) {
      case "invalid_credentials":
        return "That email and password don't match.";
      case "login_taken":
        return "That username is already taken.";
      case "email_taken":
        return "An account already exists for that email address.";
      case "rate_limited":
        return "Too many attempts. Wait a few minutes and try again.";
      case "captcha_required":
        return "Please complete the check below and try again.";
      case "captcha_failed":
        return "The check didn't pass. Give it another try.";
      case "registration_disabled":
        return "Registration is currently closed.";
      default:
        return error.message;
    }
  }
  return "Something went wrong. Try again.";
}

export function Login() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [captchaNeeded, setCaptchaNeeded] = useState(false);
  const [captchaToken, setCaptchaToken] = useState<string | null>(null);
  const captchaRef = useRef<CaptchaHandle>(null);

  const submit = useMutation({
    mutationFn: () => api.login(email, password, captchaToken),
    onSuccess: (account: Account) => {
      queryClient.setQueryData(["me"], account);
      navigate("/account");
    },
    onError: (error: unknown) => {
      if (error instanceof ApiError && error.code === "captcha_required") {
        setCaptchaNeeded(true);
        return;
      }
      // Tokens are single-use.
      captchaRef.current?.reset();
    },
  });

  const onSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    submit.mutate();
  };

  return (
    <AuthShell
      title="Welcome back"
      subtitle="Log in with your email to manage your account and characters."
      footer={
        <>
          No account yet?{" "}
          <Link to="/register" className="font-semibold text-brand-600 dark:text-brand-300">
            Create one
          </Link>
        </>
      }
    >
      <form onSubmit={onSubmit} className="flex flex-col gap-3.5">
        {submit.isError && <Alert kind="error">{messageFor(submit.error)}</Alert>}

        <Field
          label="Email"
          type="email"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
          autoComplete="email"
          autoFocus
          required
        />
        <Field
          label="Password"
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          autoComplete="current-password"
          required
        />
        <Link
          to="/forgot-password"
          className="-mt-1 self-end text-xs font-medium text-(--text-muted)
                     transition-colors hover:text-brand-600 dark:hover:text-brand-300"
        >
          Forgot your password?
        </Link>
        {captchaNeeded && <Captcha ref={captchaRef} onToken={setCaptchaToken} />}
        <Button
          type="submit"
          loading={submit.isPending}
          disabled={captchaNeeded && !captchaToken}
          className="mt-1 w-full py-3"
        >
          Log in
        </Button>
      </form>
    </AuthShell>
  );
}

export function Register() {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [captchaToken, setCaptchaToken] = useState<string | null>(null);
  const captchaRef = useRef<CaptchaHandle>(null);

  // Must not drift from the server's routes::validate_*
  const mismatch = confirm.length > 0 && confirm !== password;

  const submit = useMutation({
    mutationFn: () => api.register(email, password, captchaToken),
    onSuccess: (account: Account) => {
      queryClient.setQueryData(["me"], account);
      navigate("/account");
    },
    // Any failure spends the single-use token, `email_taken` included.
    onError: () => captchaRef.current?.reset(),
  });

  const onSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    if (mismatch) return;
    submit.mutate();
  };

  return (
    <AuthShell
      title="Create your account"
      subtitle="Sign up with your email. You'll create game logins afterwards."
      footer={
        <>
          Already registered?{" "}
          <Link to="/login" className="font-semibold text-brand-600 dark:text-brand-300">
            Log in
          </Link>
        </>
      }
    >
      <form onSubmit={onSubmit} className="flex flex-col gap-3.5">
        {submit.isError && <Alert kind="error">{messageFor(submit.error)}</Alert>}

        <Field
          label="Email"
          type="email"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
          // Keep to one line: wrapping costs height this page lacks.
          hint="We'll send a confirmation link here."
          autoComplete="email"
          autoFocus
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
        <Field
          label="Confirm password"
          type="password"
          value={confirm}
          onChange={(e) => setConfirm(e.target.value)}
          error={mismatch ? "Passwords don't match." : undefined}
          autoComplete="new-password"
          required
        />
        <Captcha ref={captchaRef} onToken={setCaptchaToken} interactionOnly />
        <Button
          type="submit"
          loading={submit.isPending}
          disabled={mismatch || !captchaToken}
          className="mt-1 w-full py-3"
        >
          Create account
        </Button>
      </form>
    </AuthShell>
  );
}
