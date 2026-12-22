import { useEffect } from "react";

const APP = "Stellwerk";

/** What the browser's tab and history call the page; the app's name again once it is left. */
export function PageTitle({ title }: { title: string }) {
  useEffect(() => {
    document.title = `${title} – ${APP}`;
    return () => {
      document.title = APP;
    };
  }, [title]);
  return null;
}
