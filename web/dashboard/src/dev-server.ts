// Proxies `/api/*` to the backend, so the session cookie works on one origin:
//
//   Terminal 1:  cargo run -p dashboard_api
//   Terminal 2:  bun run dev
import index from "../index.html";

const API_TARGET = process.env.DASHBOARD_API ?? "http://127.0.0.1:8080";
const PORT = Number(process.env.PORT ?? 3000);

const server = Bun.serve({
  port: PORT,
  development: true,

  routes: {
    "/api/*": async (request) => {
      const url = new URL(request.url);
      const target = new URL(url.pathname + url.search, API_TARGET);
      try {
        const upstream = await fetch(target, {
          method: request.method,
          headers: request.headers,
          body: request.body,
          // Bun requires this when forwarding a streaming body.
          // @ts-expect-error -- duplex is valid at runtime, missing from types
          duplex: "half",
          redirect: "manual",
        });
        // fetch() decompressed the body but kept these headers: forwarding them
        // gives ERR_CONTENT_DECODING_FAILED.
        const headers = new Headers(upstream.headers);
        headers.delete("content-encoding");
        headers.delete("content-length");
        return new Response(upstream.body, {
          status: upstream.status,
          statusText: upstream.statusText,
          headers,
        });
      } catch {
        return Response.json(
          {
            error: {
              code: "internal",
              message: `dashboard_api unreachable at ${API_TARGET} — is \`cargo run -p dashboard_api\` running?`,
            },
          },
          { status: 502 },
        );
      }
    },

    "/*": index,
  },
});

console.log(`dashboard dev server  →  ${server.url}`);
console.log(`proxying /api/*       →  ${API_TARGET}`);
