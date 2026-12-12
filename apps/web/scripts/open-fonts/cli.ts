// The open-fonts sync's commands (run from apps/web with `node scripts/open-fonts/cli.ts <command>`):
//
//   plan     rewrites open-fonts/manifest.json: the most popular open families at their latest
//            versions. The weekly workflow runs it and opens a pull request with the change.
//   upload   puts what the manifest lists, and the index, in the R2 bucket. It needs
//            R2_ACCOUNT_ID, R2_BUCKET, R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY; the workflow runs it
//            when a change to the manifest merges.
//   seed     puts the installed @fontsource families in this machine's local bucket, for
//            `wrangler dev --local` (see docs/agents/commands.md).
import { readFileSync, writeFileSync } from "node:fs";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { seed } from "./fixture.ts";
import { localStore } from "./local-store.ts";
import { type Manifest, parseManifest, writeManifest } from "./manifest.ts";
import { changesBetween, plan } from "./plan.ts";
import { npmSources } from "./registry.ts";
import { R2Store } from "./s3.ts";
import { upload } from "./upload.ts";

const MANIFEST = fileURLToPath(new URL("../../open-fonts/manifest.json", import.meta.url));

/** The environment variable `name`, or a refusal that names it. */
function required(name: string): string {
  const value = process.env[name];
  if (value === undefined || value === "") throw new Error(`${name} isn't set`);
  return value;
}

async function main(command: string | undefined): Promise<void> {
  const manifest = parseManifest(readFileSync(MANIFEST, "utf8"));
  if (command === "plan") {
    const result = await plan(manifest, npmSources());
    for (const note of result.notes) console.log(`skipped: ${note}`);
    for (const change of changesBetween(manifest, result.manifest)) console.log(change);
    writeFileSync(MANIFEST, writeManifest(result.manifest));
    console.log(`${result.manifest.families.length} families`);
  } else if (command === "upload") {
    const store = new R2Store(required("R2_ACCOUNT_ID"), required("R2_BUCKET"), {
      accessKeyId: required("R2_ACCESS_KEY_ID"),
      secretAccessKey: required("R2_SECRET_ACCESS_KEY"),
    });
    const sources = npmSources();
    const tarballOf = (family: Manifest["families"][number]) =>
      sources.tarball({
        version: family.version,
        integrity: family.integrity,
        tarball: `https://registry.npmjs.org/@fontsource/${family.id}/-/${family.id}-${family.version}.tgz`,
      });
    const done = await upload(manifest, store, tarballOf, console.log);
    console.log(`${done.uploaded.length} families uploaded, ${done.present.length} already there`);
  } else if (command === "seed") {
    const { store, dispose } = await localStore();
    const ids = process.argv.slice(3);
    console.log((await seed(store, ids.length > 0 ? ids : ["noto-sans"])).length, "files put in the local bucket");
    await dispose();
  } else {
    throw new Error("usage: cli.ts plan | upload | seed [family...]");
  }
}

main(process.argv[2]).catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
});
