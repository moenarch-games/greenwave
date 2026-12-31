// Plays web/dist (or a URL) in headless Chromium and writes pictures of it.
//
//   node scripts/check-web.mjs PLAYWRIGHT_DIRECTORY OUTPUT_DIRECTORY [URL]
//
// With target/shots/clicks.json, which the client's --screenshot writes, it plays the first lesson
// and that of the turning lane to their ends, starts a district, gives a junction's first phase more green, and compares the figures
// the page shows with those the native client came to: the hour is the same everywhere. Then it takes
// the change back, lets the same signals answer to who comes, takes that back too, marks a lane on a
// road and unmarks it, goes to the menu, and opens a file of its own.
//
// Fails if the page reports an error, never draws, or comes to other figures. Chromium has no
// WebGPU here, so this looks at the WebGL 2 page, drawn on the CPU.
import { createServer } from "node:http";
import { mkdir, readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { extname, join, resolve } from "node:path";
import { gunzipSync } from "node:zlib";

const [playwright, output, given] = process.argv.slice(2);
if (!output) throw new Error("usage: check-web.mjs PLAYWRIGHT_DIRECTORY OUTPUT_DIRECTORY [URL]");
const { chromium } = createRequire(join(resolve(playwright), "x.js"))("playwright-core");
await mkdir(output, { recursive: true });

const types = {
  ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm",
  ".ttf": "font/ttf", ".ktx2": "image/ktx2",
};
const root = resolve(import.meta.dirname, "../web/dist");
const server = createServer(async (request, response) => {
  const path = new URL(request.url, "http://x").pathname.replace(/\/$/, "/index.html");
  try {
    const body = await readFile(join(root, path));
    response.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
if (!given) await new Promise((done) => server.listen(0, "127.0.0.1", done));
const url = given ?? `http://127.0.0.1:${server.address().port}/`;

const browser = await chromium.launch({
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  const problems = [];
  page.on("pageerror", (error) => {
    if (!String(error).includes("Using exceptions for control flow")) problems.push(String(error));
  });
  page.on("console", (message) => console.log(`console ${message.type()}: ${message.text()}`));
  page.on("response", (response) => {
    if (response.status() >= 400) problems.push(`${response.status()} ${response.url()}`);
  });
  const begun = Date.now();
  await page.goto(url);
  await page.waitForSelector("body[data-ready]", { timeout: 90_000 });
  console.log(`ready after ${Date.now() - begun} ms`);
  // Frames take seconds on the CPU, and the game takes all input up to a frame in that frame: wait
  // for one frame after each input, not for time.
  const frames = (count) => page.evaluate((count) => new Promise((done) => {
    const next = () => count-- > 0 ? requestAnimationFrame(next) : done();
    next();
  }), count);
  const picture = async (name) => {
    await frames(2);
    console.log(`${name} after ${Date.now() - begun} ms`);
    return page.screenshot({ path: join(output, `${name}.png`), timeout: 90_000 });
  };
  const click = async ([x, y]) => {
    await page.mouse.move(x, y);
    await frames(1);
    await page.mouse.down();
    await frames(1);
    await page.mouse.up();
    await frames(1);
  };
  // What the game notes on the page's body.
  const told = (name) => page.evaluate((name) => document.body.dataset[name], name);
  const judged = async () => {
    await frames(2);
    await page.waitForSelector('body[data-trying="false"]', { timeout: 1_200_000 });
    await frames(1);
  };
  const same = async (what, name, wanted) => {
    const found = Number(await told(name));
    console.log(`${what}: ${found}, natively ${wanted}`);
    if (Math.abs(found - wanted) > 0.006) problems.push(`${what}: ${found}, natively ${wanted}`);
  };
  await picture("title");
  const places = JSON.parse(await readFile(join(root, "../../target/shots/clicks.json"), "utf8"));
  // The first lesson, to its end and on to the next.
  const lesson = places.lesson;
  await click(lesson.learn);
  await judged();
  if ((await told("lesson")) !== lesson.id) problems.push("the first lesson did not begin");
  if ((await told("met")) !== "false") problems.push("the lesson is passed before it is played");
  await picture("lesson");
  await click(lesson.signals);
  for (let press = 0; press < lesson.presses; press += 1) await click(lesson.longer);
  await judged();
  await same("lost by each at the lesson's end", "now", lesson.lost);
  if ((await told("met")) !== "true") problems.push("the lesson is not passed");
  await picture("lesson-passed");
  await click(lesson.next);
  if (["", lesson.id].includes(await told("lesson"))) problems.push("there is no next lesson");
  await click(lesson.menu);
  await picture("title-passed");
  // A lesson of the roads: a short lane for those who turn left.
  const turning = places.turning;
  await click(turning.learn);
  await judged();
  if ((await told("lesson")) !== turning.id) problems.push("the lesson of the lane did not begin");
  if ((await told("met")) !== "false") problems.push("that lesson is passed before it is played");
  await click(turning.road);
  await click(turning.mark);
  await judged();
  await same("lost by each at that lesson's end", "now", turning.lost);
  if ((await told("met")) !== "true") problems.push("that lesson is not passed");
  await picture("lesson-turn");
  await click(turning.menu);
  await click(places.begin);
  await picture("begun");
  await judged();
  await same("lost by each as found", "now", places.imported);
  await click(places.signals);
  await picture("chosen");
  for (let press = 0; press < places.presses; press += 1) await click(places.longer);
  await judged();
  await picture("changed");
  await same("lost by each before the change", "imported", places.imported);
  await same("lost by each with the change", "now", places.changed);
  await same("the cost", "cost", places.cost);
  if (places.changed === places.imported) problems.push("the change made no difference");
  // Meanwhile the hour on the map went on.
  const clock = Number(await told("clock"));
  await frames(20);
  if (!(Number(await told("clock")) > clock)) problems.push("the hour does not go on");
  await click(places.found);
  await judged();
  await same("lost by each once it is as found again", "now", places.imported);
  await same("the cost then", "cost", 0);
  // Another way of running the same signals.
  await click(places.answers);
  await judged();
  await picture("actuated");
  await same("lost by each with signals that answer", "now", places.answered);
  await same("the cost of that", "cost", places.answersCost);
  if (places.answered === places.imported) problems.push("signals that answer made no difference");
  await click(places.foundAgain);
  await judged();
  await same("lost by each as found at last", "now", places.imported);
  // A lane for turning left on a road: the hour begins again with it.
  await click(places.road);
  await picture("road");
  await click(places.mark);
  await judged();
  await picture("marked");
  await same("lost by each with the lane", "now", places.marked);
  await same("the cost of the lane", "cost", places.markedCost);
  if (!(places.markedCost > 0)) problems.push("the lane was not marked");
  if (places.marked === places.imported) problems.push("the lane made no difference");
  await click(places.unmark);
  await judged();
  await same("lost by each with the lanes as found", "now", places.imported);
  await click(places.menu);
  if ((await told("page")) !== "title") problems.push("the menu did not open");
  const saved = await page.evaluate(() => localStorage.getItem("greenwave/game.json"));
  // Marking lanes begins the hour again, and with it the list of what was done.
  const kept = JSON.parse(saved ?? "{}");
  if (kept.commands?.length !== 0 || Object.keys(kept.plan?.lanes ?? { none: 0 }).length !== 0) {
    problems.push(`the save does not hold what was done: ${saved?.slice(0, 200)}`);
  }
  // A file of the player's own, by the page's own input.
  const osm = gunzipSync(await readFile(join(root, "../../crates/greenwave-sim/districts/hammer-strasse.osm.gz")));
  await page.setInputFiles("#file", { name: "mine.osm", mimeType: "text/xml", buffer: osm });
  await page.waitForSelector('body[data-page="play"]', { timeout: 120_000 });
  await frames(3);
  await picture("own-file");
  await page.setInputFiles("#file", { name: "none.osm", mimeType: "text/xml", buffer: Buffer.from("no map") });
  await frames(6);
  await picture("refused-file");
  const failure = await page.textContent("#failure");
  if (failure) problems.push(failure);
  const renderer = await page.evaluate(() => document.querySelector("canvas")?.dataset.renderer);
  console.log(`renderer: ${renderer ?? "webgpu"}`);
  if (problems.length > 0) throw new Error(problems.join("\n"));
} finally {
  await browser.close();
  server.close();
}
