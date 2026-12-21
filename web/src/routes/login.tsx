import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { type FormEvent, useState } from "react";
import { UNAUTHORIZED_IS_ANSWER } from "../api/client";
import { api } from "../backend";
import { sessionQuery } from "../backend/queries";
import { Switches } from "../components/app-switches";
import { Brand } from "../components/brand";
import { Button } from "../components/ui/button";
import { Field, Input } from "../components/ui/input";
import { loginErrorMessage } from "../lib/errors";
import { m } from "../paraglide/messages.js";

export const Route = createFileRoute("/login")({ component: Login });

function Login() {
  const [password, setPassword] = useState("");
  const { data: session } = useQuery(sessionQuery);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const login = useMutation({
    mutationFn: () => api.login(password),
    meta: UNAUTHORIZED_IS_ANSWER,
    onSuccess: async (next) => {
      queryClient.setQueryData(sessionQuery.queryKey, next);
      await navigate({ to: "/" });
    },
  });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    login.mutate();
  };

  // As in Spielstand, Haul and Namarr: the name, then language and theme, then the form
  return (
    <main className="grid min-h-dvh place-items-center bg-page px-4">
      <form
        onSubmit={submit}
        className="flex w-full max-w-[380px] flex-col gap-4 rounded-[14px] border border-border bg-card p-6"
      >
        <Brand size="lg" />
        <Switches />
        {/* The page's title is the app's name, which the brand above already shows */}
        <h1 className="sr-only">Stellwerk</h1>
        {session && !session.passwordSet ? (
          <p className="text-sm text-muted-foreground">
            {m.login_no_password_before()} <code className="font-mono">stellwerk set-password</code>
            {m.login_no_password_after()}
          </p>
        ) : (
          <Field label={m.login_password()}>
            {(id) => (
              <Input
                id={id}
                type="password"
                autoComplete="current-password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                autoFocus
              />
            )}
          </Field>
        )}
        {login.error && (
          <p role="alert" className="text-sm text-danger">
            {loginErrorMessage(login.error)}
          </p>
        )}
        <Button type="submit" className="h-11" disabled={!password || login.isPending}>
          {m.login_submit()}
        </Button>
      </form>
    </main>
  );
}
