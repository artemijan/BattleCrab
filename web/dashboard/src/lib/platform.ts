/** The id is also the download page's `#hash`. */
export const PLATFORMS = [
  { id: "windows", name: "Windows", note: "10 or 11, 64-bit" },
  { id: "mac", name: "Mac", note: "Apple silicon" },
  { id: "linux", name: "Linux", note: "64-bit AppImage" },
] as const;

export type Platform = (typeof PLATFORMS)[number]["id"];

export function detectPlatform(userAgent: string): Platform | null {
  // Phones first: Android calls itself Linux, and iPhones say "like Mac OS X".
  if (/Android|iPhone|iPad|iPod/i.test(userAgent)) return null;
  if (/Windows NT/i.test(userAgent)) return "windows";
  if (/Macintosh/i.test(userAgent)) return "mac";
  if (/Linux|X11/i.test(userAgent)) return "linux";
  return null;
}

export function platformFromHash(hash: string): Platform | null {
  return PLATFORMS.find((p) => `#${p.id}` === hash)?.id ?? null;
}
