import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const host = execFileSync("rustc", ["-vV"], { encoding: "utf8" })
  .split(/\r?\n/)
  .find((line) => line.startsWith("host: "))
  ?.slice("host: ".length)
  .trim();
if (!host) throw new Error("cannot determine the Rust host triple");
const target = process.env.TAURI_ENV_TARGET_TRIPLE?.trim() || host;
const debug = (process.env.TAURI_ENV_DEBUG ?? "false").toLowerCase() === "true";
const profile = debug ? "debug" : "release";
const executable = process.platform === "win32" ? "hipposhift-mcp.exe" : "hipposhift-mcp";
const args = ["build", "-p", "forge-mcp", "--bin", "hipposhift-mcp"];
if (!debug) args.push("--release");
if (target !== host) args.push("--target", target);
execFileSync("cargo", args, { cwd: root, stdio: "inherit" });

const source = join(root, "target", ...(target !== host ? [target] : []), profile, executable);
if (!existsSync(source)) throw new Error(`sidecar was not built: ${source}`);
const outputDir = join(root, "apps", "desktop", "src-tauri", "binaries");
mkdirSync(outputDir, { recursive: true });
const extension = process.platform === "win32" ? ".exe" : "";
const destination = join(outputDir, `hipposhift-mcp-${target}${extension}`);
copyFileSync(source, destination);
console.log(`prepared MCP sidecar: ${destination}`);
