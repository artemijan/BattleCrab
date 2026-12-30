/** Made-up accounts, characters and connections. */
import type { Account, Character, ConnectedClient } from "../../src/lib/api";

/** The servers' clock in every fixture. */
export const NOW = 1_759_000_000_000;

export const ALICE: Account = { email: "alice@example.com", isVerified: true, isAdmin: false };
export const BOB: Account = { email: "bob@example.com", isVerified: true, isAdmin: false };
export const ADMIN: Account = { email: "admin@example.com", isVerified: true, isAdmin: true };

export function character(over: Partial<Character> = {}): Character {
  return {
    accountName: "alice1",
    name: "Warrior",
    level: 40,
    classId: 0,
    race: 0,
    sex: 0,
    onlineTime: 7200,
    lastAccess: 0,
    online: false,
    ...over,
  };
}

/** In the game for ten minutes, last heard from three seconds ago. */
export function client(over: Partial<ConnectedClient> & { id: number }): ConnectedClient {
  return {
    service: "game_server",
    ip: "10.0.0.1",
    port: 50000,
    connectedMs: NOW - 600_000,
    stage: "in_game",
    account: null,
    character: null,
    hwid: null,
    traffic: {
      packetsIn: 120,
      bytesIn: 4096,
      packetsOut: 900,
      bytesOut: 65536,
      lastPacketMs: NOW - 3_000,
    },
    details: {},
    ...over,
  };
}
