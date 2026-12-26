import type { ReactNode } from "react";
import { Link, useLocation } from "react-router-dom";

import { Button, Panel, cx } from "../components/ui";
import { GITHUB_NEW_ISSUE_URL, LINUX_APPIMAGE_URL, MAC_DMG_URL, WIN_SETUP_URL } from "../lib/links";
import { PLATFORMS, type Platform, detectPlatform, platformFromHash } from "../lib/platform";

function Steps({ children }: { children: ReactNode }) {
  return <ol className="mt-3 list-decimal space-y-2 pl-5 text-sm/relaxed">{children}</ol>;
}

function Hint({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="mt-4 rounded-xl border border-(--surface-border) p-4 text-sm/relaxed">
      <p className="font-semibold">{title}</p>
      <div className="mt-1.5 text-(--text-muted)">{children}</div>
    </div>
  );
}

function Key({ children }: { children: ReactNode }) {
  return <span className="font-semibold text-(--text)">{children}</span>;
}

function WindowsCard() {
  return (
    <Panel strong className="animate-rise p-6 sm:p-7">
      <div className="flex flex-wrap items-center gap-4">
        <div className="min-w-56 flex-1">
          <h2 className="text-xl font-bold">Windows</h2>
          <p className="mt-1 text-sm text-(--text-muted)">
            Windows 10 (version 1607) or 11, 64-bit · a DirectX 12 graphics card · about 10 GB free
            space. Installer about 75 MB.
          </p>
        </div>
        <a href={WIN_SETUP_URL}>
          <Button className="px-6 py-3">Download for Windows</Button>
        </a>
      </div>

      <h3 className="mt-6 font-semibold">Installing</h3>
      <Steps>
        <li>
          Download <Key>BattleCrabSetup.exe</Key> with the button above. If your browser says the
          file "isn't commonly downloaded", keep it: in Edge open the <Key>…</Key> menu next to the
          download → <Key>Keep</Key> → <Key>Show more</Key> → <Key>Keep anyway</Key>; in Chrome
          click <Key>Keep</Key>.
        </li>
        <li>
          Open the file. Windows may show a blue <Key>"Windows protected your PC"</Key> window.
          Click <Key>More info</Key>, then <Key>Run anyway</Key>.
        </li>
        <li>
          Follow the installer: <Key>Next</Key>, choose a folder (the default is fine),{" "}
          <Key>Install</Key>. No administrator rights are needed. Only if your PC lacks the
          Microsoft Visual C++ runtime does Windows ask once for permission to install it — answer{" "}
          <Key>Yes</Key>.
        </li>
        <li>
          Leave <Key>Launch BattleCrab</Key> ticked and click <Key>Finish</Key>. BattleCrab
          downloads the game (about 9 GB) and starts it. You'll find it in the Start menu and on the
          desktop.
        </li>
      </Steps>

      <Hint title="Updates and uninstalling">
        BattleCrab checks for updates every time you open it and downloads only what changed. To
        remove it, go to Settings → Apps → Installed apps → BattleCrab → Uninstall; you can choose
        whether to delete the downloaded game data too.
      </Hint>
      <Hint title="My antivirus blocked it">
        Some antivirus programs are wary of any new program they haven't seen before. If yours
        quarantines BattleCrab, restore it and add an exception for the BattleCrab folder (by
        default <code className="text-xs">%LOCALAPPDATA%\Programs\BattleCrab</code>).
      </Hint>
    </Panel>
  );
}

function MacCard() {
  return (
    <Panel strong className="animate-rise p-6 sm:p-7">
      <div className="flex flex-wrap items-center gap-4">
        <div className="min-w-56 flex-1">
          <h2 className="text-xl font-bold">Mac</h2>
          <p className="mt-1 text-sm text-(--text-muted)">
            Apple silicon (M1 or newer) · macOS 14 or later · about 10 GB free space. Disk image
            about 140 MB.
          </p>
        </div>
        <a href={MAC_DMG_URL}>
          <Button className="px-6 py-3">Download for Mac</Button>
        </a>
      </div>

      <h3 className="mt-6 font-semibold">Installing</h3>
      <Steps>
        <li>
          Open the downloaded <Key>BattleCrab.dmg</Key> and drag <Key>BattleCrab</Key> onto{" "}
          <Key>Applications</Key>.
        </li>
        <li>
          Open BattleCrab from Applications. macOS says{" "}
          <Key>"Apple could not verify BattleCrab"</Key> — click <Key>Done</Key>.
        </li>
        <li>
          Open <Key>System Settings → Privacy &amp; Security</Key>, scroll down to Security and
          click <Key>Open Anyway</Key> next to BattleCrab. Confirm with your password or Touch ID.
        </li>
        <li>
          BattleCrab downloads the game (about 9 GB) and starts it. From then on it opens normally.
        </li>
      </Steps>

      <Hint title="Updates and uninstalling">
        BattleCrab checks for updates every time you open it and downloads only what changed. To
        remove it, drag BattleCrab from Applications to the Trash.
      </Hint>
    </Panel>
  );
}

function LinuxCard() {
  return (
    <Panel strong className="animate-rise p-6 sm:p-7">
      <div className="flex flex-wrap items-center gap-4">
        <div className="min-w-56 flex-1">
          <h2 className="text-xl font-bold">Linux</h2>
          <p className="mt-1 text-sm text-(--text-muted)">
            64-bit PC (x86_64) · a graphics card with Vulkan · about 10 GB free space. AppImage
            about 90 MB.
          </p>
        </div>
        <a href={LINUX_APPIMAGE_URL}>
          <Button className="px-6 py-3">Download for Linux</Button>
        </a>
      </div>

      <h3 className="mt-6 font-semibold">Installing</h3>
      <Steps>
        <li>
          Download <Key>BattleCrab.AppImage</Key> and move it to a folder of your own, such as{" "}
          <Key>Applications</Key> in your home folder. It updates itself there.
        </li>
        <li>
          Allow it to run: right-click the file → <Key>Properties</Key> → allow running it as a
          program. Or in a terminal: <code className="text-xs">chmod +x BattleCrab.AppImage</code>
        </li>
        <li>
          Open it. BattleCrab downloads the game (about 9 GB) and starts it. To see the download
          progress, install <Key>zenity</Key> or start it from a terminal:{" "}
          <code className="text-xs">./BattleCrab.AppImage</code>
        </li>
      </Steps>

      <Hint title="Updates and uninstalling">
        BattleCrab checks for updates every time you open it and downloads only what changed. To
        remove it, delete the AppImage and the game data in{" "}
        <code className="text-xs">~/.config/Epic/L2Client</code>.
      </Hint>
    </Panel>
  );
}

const CARDS: Record<Platform, () => ReactNode> = {
  windows: WindowsCard,
  mac: MacCard,
  linux: LinuxCard,
};

/**
 * All three systems, always visible, so everyone sees what is supported. They
 * are links to a `#hash`, which makes each system's page shareable.
 */
function PlatformPicker({ selected, own }: { selected: Platform; own: Platform | null }) {
  return (
    <nav aria-label="Your system" className="grid grid-cols-3 gap-2 sm:gap-3">
      {PLATFORMS.map((p) => {
        const active = p.id === selected;
        return (
          <Link
            key={p.id}
            to={`#${p.id}`}
            replace
            aria-current={active ? "true" : undefined}
            className={cx(
              "rounded-2xl border px-2 py-4 text-center transition-colors duration-200 sm:px-4",
              active
                ? "border-accent-400 bg-(--surface-strong)"
                : "border-(--surface-border) bg-(--surface) hover:bg-(--surface-strong)",
            )}
          >
            <span className="block text-base font-bold sm:text-lg">{p.name}</span>
            <span className="mt-0.5 block text-xs text-(--text-muted)">
              {p.id === own ? "Your system" : p.note}
            </span>
          </Link>
        );
      })}
    </nav>
  );
}

/**
 * Why Windows and macOS warn, said plainly. Players who are told up front what
 * the warning is and why it appears trust the download; players who meet it
 * unannounced assume the worst.
 */
function WhyWarnings() {
  return (
    <Panel className="animate-rise p-6 sm:p-7">
      <h2 className="text-xl font-bold">Why do Windows and macOS warn about BattleCrab?</h2>
      <div className="mt-3 space-y-3 text-sm/relaxed text-(--text-muted)">
        <p>
          Both systems trust a program fully only when it is signed with a certificate bought from
          Microsoft's or Apple's partners, and when many people have already run it. BattleCrab is a
          free community project and is not signed yet, so Windows SmartScreen and macOS Gatekeeper
          treat it the way they treat any new program from a publisher they don't know. The warning
          says "we don't know this program", not "this program is harmful".
        </p>
        <p>
          What keeps you safe instead: download only from this page. Every file comes over HTTPS
          from <code className="text-xs">static.battlecrab.com</code>, and BattleCrab checks each
          downloaded game file against its SHA-256 checksum before using it, so a damaged or altered
          file is never started.
        </p>
        <p>
          BattleCrab installs only for your user account and needs no administrator rights. The
          single exception is Microsoft's own Visual C++ runtime on Windows, if it's missing.
        </p>
      </div>
    </Panel>
  );
}

export function Download() {
  const { hash } = useLocation();
  const own = detectPlatform(navigator.userAgent);
  // A phone has no client of its own; most of its owners play on Windows.
  const selected = platformFromHash(hash) ?? own ?? "windows";
  const Card = CARDS[selected];

  return (
    <div className="pb-8">
      <section className="animate-rise py-10 text-center sm:py-12">
        <h1 className="text-balance text-4xl font-black tracking-tight sm:text-5xl">
          Download BattleCrab
        </h1>
        <p className="mx-auto mt-4 max-w-xl text-pretty text-(--text-muted)">
          One small installer for your system. It downloads the game, keeps it up to date and
          connects you to the server — create an account first, then log in with it in game.
        </p>
      </section>

      <PlatformPicker selected={selected} own={own} />

      <div className="mt-4">
        <Card key={selected} />
      </div>

      {selected !== "linux" && (
        <div className="mt-4">
          <WhyWarnings />
        </div>
      )}

      <p className="mt-6 text-center text-xs text-(--text-faint)">
        Stuck somewhere?{" "}
        <a
          href={GITHUB_NEW_ISSUE_URL}
          target="_blank"
          rel="noreferrer noopener"
          className="underline hover:text-(--text)"
        >
          Tell us on GitHub
        </a>
        .
      </p>
    </div>
  );
}
