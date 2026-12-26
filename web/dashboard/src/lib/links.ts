/**
 * Off-site destinations, in one place.
 *
 * The repository URL is spelled out in the footer, in the landing page's
 * feedback notice and (indirectly) in the issue links below. Renaming the repo
 * with those copies scattered leaves a half-broken site, so they all derive
 * from `GITHUB_URL`.
 */
export const GITHUB_URL = "https://github.com/artemijan/BattleCrab";

/** The issue list — what has already been reported, and what is being worked on. */
export const GITHUB_ISSUES_URL = `${GITHUB_URL}/issues`;

/**
 * Straight to the blank issue form.
 *
 * Not `/issues/new/choose`: there are no issue templates in the repo, and that
 * path only makes sense once there are. GitHub sends a signed-out visitor
 * through the login screen and back here, so the link works either way.
 */
export const GITHUB_NEW_ISSUE_URL = `${GITHUB_URL}/issues/new`;

// The native Mac client's disk image under a name that stays: always the newest build (L2MacOS tools/r2_upload.py
// publishes it, cached 5 minutes). The app downloads and updates the game itself.
export const MAC_DMG_URL = "https://static.battlecrab.com/client/mac/BattleCrab.dmg";

// The Windows installer under a name that stays: always the newest build (L2MacOS tools/r2_upload.py publishes it).
// It installs the BattleCrab launcher per user (no admin), which downloads and updates the game itself.
export const WIN_SETUP_URL = "https://static.battlecrab.com/client/win/BattleCrabSetup.exe";

// The Linux AppImage under a name that stays: always the newest build (L2MacOS tools/r2_upload.py publishes it,
// cached 5 minutes). It downloads and updates the game itself.
export const LINUX_APPIMAGE_URL = "https://static.battlecrab.com/client/linux/BattleCrab.AppImage";
