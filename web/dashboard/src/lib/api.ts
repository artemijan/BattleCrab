// Auth is an HttpOnly session cookie: every request needs
// `credentials: "include"`.

export type ApiErrorCode =
  | "bad_request"
  | "invalid_credentials"
  | "unauthorized"
  | "login_taken"
  | "email_taken"
  | "email_not_verified"
  | "too_many_game_accounts"
  | "registration_disabled"
  | "forbidden"
  | "account_banned"
  | "not_found"
  | "rate_limited"
  | "captcha_required"
  | "captcha_failed"
  | "invalid_token"
  /** 503: a feature switched off on the server. */
  | "unavailable"
  /** 502: a game or login server did not answer. */
  | "upstream"
  | "internal";

export class ApiError extends Error {
  constructor(
    readonly code: ApiErrorCode,
    message: string,
    readonly status: number,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

export type Account = {
  email: string | null;
  isVerified: boolean;
  isAdmin: boolean;
};

export type GameAccount = string;

export type Character = {
  accountName: string;
  name: string;
  level: number;
  classId: number;
  race: number;
  sex: number;
  onlineTime: number;
  lastAccess: number;
  online: boolean;
};

export type ServerStatus = {
  online: boolean;
  playersOnline: number;
};

export type CharacterItem = {
  objectId: number;
  itemId: number;
  name: string;
  /** `Weapon`, `Armor`, `EtcItem`, or `Unknown` when off-catalog. */
  type: string;
  icon: string | null;
  count: number;
  enchant: number;
  equipped: boolean;
  /** Server `PaperdollSlot` id; null in the bag. */
  slot: number | null;
  quest: boolean;
};

export type CharacterItems = {
  /** Carried and worn, worn gear first. */
  inventory: CharacterItem[];
  warehouse: CharacterItem[];
};

export type AdminMasterSummary = {
  email: string;
  isVerified: boolean;
  accessLevel: number;
  /** SQLite's CURRENT_TIMESTAMP text, e.g. "2026-07-23 10:15:00". */
  createdTime: string;
  /** Millis since epoch; 0 when the account never logged in. */
  lastActive: number;
  gameAccounts: number;
  characters: number;
};

export type AdminGameAccount = {
  login: string;
  /** Owning master's address; null for a row auto-created by the login server. */
  email: string | null;
  accessLevel: number;
  lastActive: number;
  lastIp: string | null;
  characters: number;
};

/** Server-side sort whitelist for the master list — must match `MasterSort::parse`. */
export type AdminSortKey =
  | "created"
  | "email"
  | "accessLevel"
  | "verified"
  | "lastActive"
  | "gameAccounts"
  | "characters";

export type AdminSortDir = "asc" | "desc";

export type AdminAccountList = {
  total: number;
  accounts: AdminMasterSummary[];
};

export type AdminAccountDetail = {
  master: AdminMasterSummary;
  gameAccounts: AdminGameAccount[];
  characters: Character[];
};

export type MonitorService = "game_server" | "login_server";

export type MonitorServiceStatus = {
  service: MonitorService;
  address: string;
  up: boolean;
  lastPollMs: number | null;
  lastSampleTs: number | null;
  startedMs: number | null;
  lastError: string | null;
  uptimeSeconds: number | null;
};

export type MonitorServices = {
  services: MonitorServiceStatus[];
  pollSeconds: number;
  retentionDays: number;
};

/**
 * Bucketed series, columnar: `ts[i]` pairs with `series[name][i]`. `sum`
 * series are per-bucket totals (divide by `intervalMs` for a rate), `max`
 * series the bucket's peak.
 */
export type MonitorSeries = {
  from: number;
  to: number;
  bucketMs: number;
  aggregation: Record<string, "sum" | "max">;
  ts: number[];
  /** Raw samples per bucket — fewer than expected is a gap. */
  samples: number[];
  intervalMs: number[];
  series: Record<string, Array<number | null>>;
};

export type ClientStage =
  | "handshaking"
  | "logged_in"
  | "joining_game"
  | "authenticating"
  | "lobby"
  | "entering"
  | "in_game";

export type ClientTraffic = {
  packetsIn: number;
  bytesIn: number;
  packetsOut: number;
  bytesOut: number;
  /** Epoch ms of the client's last packet; null before its first. */
  lastPacketMs: number | null;
};

export type ConnectedClient = {
  service: MonitorService;
  /** Unique per server process; pair with `service` for a key. */
  id: number;
  ip: string;
  port: number;
  connectedMs: number;
  stage: ClientStage | string;
  account: string | null;
  character: string | null;
  /** MAC address; null when the client never reported it. */
  hwid: string | null;
  traffic: ClientTraffic;
  details: ClientDetails;
};

type Gauge = { cur: number; max: number };

export type ClientDetails = {
  /** Game server. */
  protocolVersion?: number;
  hardware?: {
    cpu: string;
    cpuSpeedMhz: number;
    cpuCores: number;
    gpu: string;
    gpuDriver: string;
    windows: string;
  };
  lobbyCharacters?: Array<{ name: string; level: number; classId: number }>;
  character?: {
    objectId: number;
    name: string;
    title: string;
    level: number;
    classId: number;
    baseClassId: number;
    race: number;
    clan: string | null;
    accessLevel: number;
    hero: boolean;
    noble: boolean;
    reputation: number;
    pvpKills: number;
    pkKills: number;
    position: { x: number; y: number; z: number } | null;
    hp: Gauge | null;
    mp: Gauge | null;
    cp: Gauge | null;
    dead: boolean;
  };
  /** Login server. */
  accessLevel?: number;
  lastServer?: number;
  joiningServer?: number;
};

export type TargetAnswer = { service: MonitorService; up: boolean; error: string | null };

export type ConnectedClients = {
  /** The dashboard's clock; measure durations from it. */
  nowMs: number;
  clients: ConnectedClient[];
  sources: TargetAnswer[];
};

export type IpBan = {
  /** An address; trailing `.0` octets make it a range (10.1.2.0 = 10.1.2.*). */
  ip: string;
  /** Epoch ms; null for a permanent ban. */
  expiresAt: number | null;
  reason: string;
  /** The admin's address, or `login_server` / `game_server` for automatic bans. */
  bannedBy: string;
  createdAt: number;
};

export type IpBans = {
  nowMs: number;
  bans: IpBan[];
};

export type IpBanInput = { ip: string; expiresAt: number | null; reason: string };

export type IpBanCreated = {
  ban: IpBan;
  disconnected: number;
  disconnectErrors: string[];
};

export type LogStreamInfo = {
  service: string;
  /** `diagnostic`, `error`, or `audit:<category>`. */
  stream: string;
  files: number;
  oldest: number | null;
  newestEnd: number | null;
};

export type LogStreams = {
  streams: LogStreamInfo[];
  sources: TargetAnswer[];
};

export type LogHit = {
  file: string;
  offset: number;
  ts: number | null;
  /** A parsed JSON line (diagnostic, audit) or a raw text line (`_error.log`). */
  line: Record<string, unknown> | string;
};

export type LogSearchResult = {
  service: string;
  stream: string;
  from: number;
  to: number;
  hits: LogHit[];
  cursor: string | null;
  stopped: "limit" | "maxBytes" | "deadline" | null;
  /** The scan hit a time or size budget before covering the range. */
  truncated: boolean;
  scannedBytes: number;
  filesScanned: string[];
  skippedOversized: number;
};

export type LogSearchParams = {
  service: string;
  stream: string;
  from: number;
  to: number;
  q: string;
  regex: boolean;
  /** Minimum level; omit for audit streams. */
  level?: string;
  limit?: number;
  cursor?: string;
};

// Substituted by build.ts; absent under `bun run dev`, which proxies the
// relative path. It must be a bare identifier: a `typeof process` guard is false
// in the browser, and the substituted value would silently never be read.
declare const __API_BASE__: string | undefined;

const BASE = (typeof __API_BASE__ !== "undefined" && __API_BASE__) || "/api/v1";

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`${BASE}${path}`, {
    ...init,
    credentials: "include",
    headers: {
      "Content-Type": "application/json",
      // CSRF protection: the server requires it on mutations.
      "X-Requested-With": "XMLHttpRequest",
      ...init?.headers,
    },
  });

  if (response.status === 204) return undefined as T;

  const text = await response.text();
  // biome-ignore lint/suspicious/noExplicitAny: the caller names the type.
  let body: any = null;
  try {
    body = text ? JSON.parse(text) : null;
  } catch (error) {
    // A proxy's error page is not JSON.
    if (response.ok) throw error;
  }

  if (!response.ok) {
    const error = body?.error;
    throw new ApiError(
      error?.code ?? "internal",
      error?.message ?? "Something went wrong.",
      response.status,
    );
  }
  return body as T;
}

const post = <T>(path: string, body: unknown) =>
  request<T>(path, { method: "POST", body: JSON.stringify(body) });

const put = <T>(path: string, body: unknown) =>
  request<T>(path, { method: "PUT", body: JSON.stringify(body) });

const del = <T>(path: string) => request<T>(path, { method: "DELETE" });

export const api = {
  register: (email: string, password: string, captchaToken: string | null) =>
    post<Account>("/auth/register", { email, password, captchaToken }),

  login: (email: string, password: string, captchaToken?: string | null) =>
    post<Account>("/auth/login", { email, password, captchaToken }),

  resendVerification: () => post<void>("/auth/resend-verification", {}),

  logout: () => post<void>("/auth/logout", {}),

  me: () => request<Account>("/auth/me"),

  forgotPassword: (email: string, captchaToken: string | null) =>
    post<void>("/auth/forgot-password", { email, captchaToken }),

  resetPassword: (token: string, password: string) =>
    post<void>("/auth/reset-password", { token, password }),

  changePassword: (currentPassword: string, newPassword: string) =>
    post<void>("/account/password", { currentPassword, newPassword }),

  // No session required: the emailed link may open in another browser.
  verifyEmail: (token: string) =>
    request<void>(`/account/email/verify?token=${encodeURIComponent(token)}`),

  gameAccounts: () => request<GameAccount[]>("/account/game-accounts"),

  createGameAccount: (login: string, password: string) =>
    post<{ login: string }>("/account/game-accounts", { login, password }),

  characters: () => request<Character[]>("/account/characters"),

  characterItems: (name: string) =>
    request<CharacterItems>(`/account/characters/${encodeURIComponent(name)}/items`),

  status: () => request<ServerStatus>("/server/status"),

  admin: {
    accounts: (q: string, offset: number, limit: number, sort: AdminSortKey, dir: AdminSortDir) =>
      request<AdminAccountList>(
        `/admin/accounts?q=${encodeURIComponent(q)}&offset=${offset}&limit=${limit}` +
          `&sort=${sort}&dir=${dir}`,
      ),

    account: (email: string) =>
      request<AdminAccountDetail>(`/admin/accounts/${encodeURIComponent(email)}`),

    verifyMaster: (email: string) =>
      post<void>(`/admin/accounts/${encodeURIComponent(email)}/verify`, {}),

    setMasterAccessLevel: (email: string, level: number) =>
      post<void>(`/admin/accounts/${encodeURIComponent(email)}/access-level`, { level }),

    searchGameAccounts: (q: string, limit: number) =>
      request<AdminGameAccount[]>(`/admin/game-accounts?q=${encodeURIComponent(q)}&limit=${limit}`),

    /** The account gets the admin's access level: a GM account. */
    createGameAccount: (login: string, password: string) =>
      post<void>(`/admin/game-accounts`, { login, password }),

    setGameAccountAccessLevel: (login: string, level: number) =>
      post<void>(`/admin/game-accounts/${encodeURIComponent(login)}/access-level`, { level }),

    setGameAccountPassword: (login: string, password: string) =>
      post<void>(`/admin/game-accounts/${encodeURIComponent(login)}/password`, { password }),

    monitor: {
      services: () => request<MonitorServices>("/admin/monitor/services"),

      series: (service: MonitorService, from: number, to: number, maxPoints: number) =>
        request<MonitorSeries>(
          `/admin/monitor/series?service=${service}&from=${from}&to=${to}&maxPoints=${maxPoints}`,
        ),

      clients: () => request<ConnectedClients>("/admin/monitor/clients"),

      /** 404 when the connection already left. */
      disconnect: (c: ConnectedClient) =>
        post<void>("/admin/monitor/clients/disconnect", {
          service: c.service,
          id: c.id,
          connectedMs: c.connectedMs,
          ip: c.ip,
          account: c.account,
        }),
    },

    ipBans: {
      list: () => request<IpBans>("/admin/ip-bans"),

      /** Replaces a ban already on `ip`. */
      create: (ban: IpBanInput, disconnect: boolean) =>
        post<IpBanCreated>("/admin/ip-bans", { ...ban, disconnect }),

      update: (ip: string, ban: IpBanInput) =>
        put<IpBan>(`/admin/ip-bans/${encodeURIComponent(ip)}`, ban),

      remove: (ip: string) => del<void>(`/admin/ip-bans/${encodeURIComponent(ip)}`),
    },

    logs: {
      streams: () => request<LogStreams>("/admin/logs/streams"),

      search: (p: LogSearchParams) => {
        const qs = new URLSearchParams({
          service: p.service,
          stream: p.stream,
          from: String(p.from),
          to: String(p.to),
          q: p.q,
          regex: String(p.regex),
        });
        if (p.level) qs.set("level", p.level);
        if (p.limit) qs.set("limit", String(p.limit));
        if (p.cursor) qs.set("cursor", p.cursor);
        return request<LogSearchResult>(`/admin/logs/search?${qs}`);
      },
    },
  },
};
