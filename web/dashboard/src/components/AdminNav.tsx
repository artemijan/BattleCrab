import { Link, useLocation } from "react-router-dom";

import { cx } from "./ui";

const SECTIONS = [
  // Not NavLink: Accounts also owns the per-account pages, and NavLink would
  // override `aria-current`.
  {
    to: "/admin",
    label: "Accounts",
    active: (path: string) => path === "/admin" || path.startsWith("/admin/accounts/"),
  },
  {
    to: "/admin/monitor",
    label: "Monitoring",
    active: (path: string) => path.startsWith("/admin/monitor"),
  },
  {
    to: "/admin/audit",
    label: "Audit",
    active: (path: string) => path.startsWith("/admin/audit"),
  },
  { to: "/admin/logs", label: "Logs", active: (path: string) => path.startsWith("/admin/logs") },
] as const;

export function AdminNav() {
  const { pathname } = useLocation();
  return (
    // Wraps: a scroll box would clip the active tab's aura.
    <nav aria-label="Admin sections" className="flex flex-wrap gap-1">
      {SECTIONS.map((s) => (
        <Link
          key={s.to}
          to={s.to}
          aria-current={s.active(pathname) ? "page" : undefined}
          className={cx(
            "rounded-xl px-3.5 py-1.5 text-sm font-medium whitespace-nowrap",
            "transition-[color,background-color,box-shadow] duration-200",
            s.active(pathname)
              ? "aura text-brand-600 dark:text-brand-100"
              : "text-(--text-muted) hover:bg-(--surface-strong) hover:text-(--text)",
          )}
        >
          {s.label}
        </Link>
      ))}
    </nav>
  );
}
