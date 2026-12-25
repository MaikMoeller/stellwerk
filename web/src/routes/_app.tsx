import { createFileRoute, Outlet, redirect } from "@tanstack/react-router";
import { currentSession } from "../backend/session";
import { DraftsProvider } from "../components/drafts";
import { Layout } from "../components/layout";
import { NoticeProvider } from "../components/notice";

/** Everything but the login page: only for the logged-in admin. */
export const Route = createFileRoute("/_app")({
  beforeLoad: async ({ context }) => {
    const session = await currentSession(context.queryClient);
    if (!session.loggedIn) throw redirect({ to: "/login" });
  },
  component: () => (
    <DraftsProvider>
      <Layout>
        <NoticeProvider>
          <Outlet />
        </NoticeProvider>
      </Layout>
    </DraftsProvider>
  ),
});
