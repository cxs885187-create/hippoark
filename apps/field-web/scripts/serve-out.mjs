import { createReadStream, existsSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(fileURLToPath(new URL("../out", import.meta.url)));
const port = Number(process.env.PORT ?? 4173);

const mimeTypes = {
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".ico": "image/x-icon",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".map": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
};

function resolveRequestPath(requestPath) {
  const decoded = decodeURIComponent(requestPath.split("?")[0] || "/");
  const relative = decoded.replace(/^\/+/, "");
  const safePath = normalize(relative).replace(/^(\.\.(\/|\\|$))+/, "");
  const directPath = join(root, safePath);

  if (existsSync(directPath) && statSync(directPath).isFile()) {
    return directPath;
  }

  const candidates = [];
  if (safePath === "") {
    candidates.push(join(root, "index.html"));
  } else {
    const withoutTrailingSlash = safePath.replace(/\/+$/, "");
    candidates.push(join(root, `${withoutTrailingSlash}.html`));
    candidates.push(join(root, withoutTrailingSlash, "index.html"));
    candidates.push(join(root, withoutTrailingSlash, "index.txt"));
  }

  return candidates.find((candidate) => existsSync(candidate) && statSync(candidate).isFile()) ?? null;
}

const server = createServer((request, response) => {
  const filePath = resolveRequestPath(request.url ?? "/");
  if (!filePath) {
    response.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
    response.end("Not found");
    return;
  }

  const contentType = mimeTypes[extname(filePath)] ?? "application/octet-stream";
  response.writeHead(200, { "cache-control": "no-cache", "content-type": contentType });
  createReadStream(filePath).pipe(response);
});

server.listen(port, "127.0.0.1", () => {
  console.log(`Serving ${root} at http://127.0.0.1:${port}`);
});
