// Not in App.tsx: pages importing App, which imports them, is a cycle that
// yields `undefined` at module init.
import { useQuery } from "@tanstack/react-query";

import { ApiError, api, type Account } from "./api";

/** `null`, not an error, when logged out. */
export function useAccount() {
  return useQuery<Account | null>({
    queryKey: ["me"],
    queryFn: async () => {
      try {
        return await api.me();
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) return null;
        throw error;
      }
    },
  });
}
