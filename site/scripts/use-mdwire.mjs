// Installs the `@minjun0219/mdwire` version named in `site/mdwire-version` before a CI or deploy build.
// CI 와 배포 빌드에 앞서 `site/mdwire-version` 에 적힌 판의 `@minjun0219/mdwire` 를 깐다.
//
// The release pull request writes that file, so merging it starts the production build a few minutes before npm has
// the package. That build waits, and fails if the package does not come: the site being served stays as it is.
// Other CI builds try once and keep the installed version if that fails.
// 그 파일은 릴리스 PR 이 고친다. 그래서 머지하면 npm 에 패키지가 올라오기 몇 분 전에 프로덕션 빌드가 시작된다. 그
// 빌드는 기다리고, 끝내 올라오지 않으면 실패한다. 서빙 중인 사이트는 그대로다. 그 밖의
// CI 빌드는 한 번 시도하고, 실패하면 깔려 있는 판을 그대로 쓴다.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";

const PKG = "@minjun0219/mdwire";
// Workers Builds stops a build at 20 minutes. This leaves room for the build itself.
// Workers Builds 는 20분에 빌드를 끊는다. 빌드 자체에 쓸 시간을 남긴다.
const WAIT_MS = 15 * 60_000;
const RETRY_MS = 20_000;

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const version = read("mdwire-version").trim();
const installed = JSON.parse(read(`node_modules/${PKG}/package.json`)).version;

const { env } = process;
const forced = process.argv.includes("--force");
const production = env.WORKERS_CI === "1" && env.WORKERS_CI_BRANCH === "main";

// pnpm 11 refuses versions younger than a day by default. This is our own package, so take it right away.
// pnpm 11 은 기본값으로 하루가 안 된 판을 거절한다. 우리 패키지라 바로 받는다.
const install = () =>
  spawnSync("pnpm", ["add", "--save-exact", "--config.minimum-release-age=0", `${PKG}@${version}`], {
    cwd: root,
    stdio: "inherit",
  }).status === 0;

// A local build leaves package.json alone unless asked with `--force`.
// 로컬 빌드는 `--force` 를 주지 않으면 package.json 을 건드리지 않는다.
if (installed !== version && (forced || env.CI || env.WORKERS_CI)) {
  const deadline = Date.now() + (production ? WAIT_MS : 0);
  let done = install();
  while (!done && Date.now() < deadline) {
    console.log(`waiting for ${PKG}@${version} on npm`);
    await sleep(RETRY_MS);
    done = install();
  }
  if (!done && (production || forced)) {
    console.error(`could not install ${PKG}@${version}`);
    process.exit(1);
  }
  if (!done) console.log(`building with ${PKG}@${installed} instead of ${version}`);
}
