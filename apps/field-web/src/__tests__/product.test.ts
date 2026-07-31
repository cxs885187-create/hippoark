import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";

const root = process.cwd();
const repoRoot = path.resolve(root, "../..");

function readTomlString(source: string, key: string): string {
  const pattern = new RegExp(`^${key}\\s*=\\s*"(.+?)"?\\s*$`, "m");
  const match = source.match(pattern);
  assert.ok(match, `product.toml must contain ${key}`);
  return match[1];
}

test("generated product constants mirror root product.toml", () => {
  const generatedPath = path.join(root, "src/lib/product.generated.ts");
  assert.ok(existsSync(generatedPath), "product.generated.ts must be generated before tests");

  const productToml = readFileSync(path.join(repoRoot, "product.toml"), "utf8");
  const generated = readFileSync(generatedPath, "utf8");

  const expected = {
    nameZh: readTomlString(productToml, "name_zh"),
    shortName: readTomlString(productToml, "short_name"),
    version: readTomlString(productToml, "version"),
    registrationVersion: readTomlString(productToml, "registration_version"),
  };

  for (const [key, value] of Object.entries(expected)) {
    assert.match(generated, new RegExp(`\\b${key}:\\s*${JSON.stringify(value)}`));
  }
});

test("field web imports product identity through the stable product module", () => {
  const productModulePath = path.join(root, "src/lib/product.ts");
  assert.ok(existsSync(productModulePath), "product.ts must provide the stable import path");

  const source = readFileSync(productModulePath, "utf8");
  assert.match(source, /from\s+["']\.\/product\.generated["']/);
});
