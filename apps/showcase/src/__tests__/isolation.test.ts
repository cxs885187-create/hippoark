import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";

const root = process.cwd();

function sourceFiles(dir: string): string[] {
  if (!existsSync(dir)) {
    return [];
  }

  return readdirSync(dir).flatMap((entry) => {
    const absolute = path.join(dir, entry);
    const stats = statSync(absolute);

    if (stats.isDirectory()) {
      if (entry === "__tests__") {
        return [];
      }

      return sourceFiles(absolute);
    }

    return /\.(ts|tsx)$/.test(entry) ? [absolute] : [];
  });
}

test("is a static exported public showcase", () => {
  const configPath = path.join(root, "next.config.ts");
  assert.ok(existsSync(configPath), "showcase must have its own Next config");
  assert.match(readFileSync(configPath, "utf8"), /output:\s*["']export["']/);

  assert.ok(existsSync(path.join(root, "src/app/page.tsx")), "showcase must expose a public home page");
  assert.ok(existsSync(path.join(root, "src/app/about/page.tsx")), "showcase must expose a public about page");
});

test("contains no Field API client or private route", () => {
  const files = sourceFiles(path.join(root, "src"));
  assert.ok(files.length > 0, "showcase source files must exist");

  const source = files.map((file) => readFileSync(file, "utf8")).join("\n");
  assert.doesNotMatch(source, /\/api\/v1\/subjects/);
  assert.doesNotMatch(source, /NEXT_PUBLIC_FIELD_API/);
  assert.doesNotMatch(source, /research\/login/);
});
