// Usage: node gen_icons.mjs <tsxSourceDirOrFile> <app/src/main/java> <cacheDir>
// Writes appicons/AppIcons.kt and prints the generated icon names, one per line.
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { execSync } from "node:child_process";

const [input, javaDir, cacheDir] = process.argv.slice(2).map((p) => path.resolve(p));
const SKIP = new Set(["node_modules", ".next", ".git", "build", "dist", "out"]);

function* sources(p) {
  if (fs.statSync(p).isFile()) {
    if (/\.(tsx|ts|jsx|js)$/.test(p)) yield p;
    return;
  }
  for (const n of fs.readdirSync(p)) if (!SKIP.has(n)) yield* sources(path.join(p, n));
}

// 1. Find every icon the app imports.
const wanted = new Map(); // local name -> { lib, name }
const importRx = /import\s*\{([^}]*)\}\s*from\s*["'](lucide-react|react-icons\/[a-z0-9]+)["']/g;
for (const file of sources(input)) {
  for (const [, list, lib] of fs.readFileSync(file, "utf8").matchAll(importRx)) {
    for (const item of list.split(",")) {
      const [name, local = name] = item.trim().split(/\s+as\s+/);
      if (!/^[A-Z]\w*$/.test(name) || name === "LucideIcon") continue;
      const old = wanted.get(local);
      if (old && (old.lib !== lib || old.name !== name))
        console.error(`[WARN] "${local}" means two different icons; using ${old.lib}`);
      else wanted.set(local, { lib, name });
    }
  }
}

// 2. Load a package from the project, then from the cache, installing it if missing.
const startDir = fs.statSync(input).isFile() ? path.dirname(input) : input;
const projectRequire = createRequire(path.join(startDir, "_.js"));
const cacheRequire = createRequire(path.join(cacheDir, "_.js"));
const tried = new Set();

// The library, React and react-dom must all come from the same node_modules folder.
function fromOne(req, lib, name) {
  try {
    const root = (id) => req.resolve(id).split(`${path.sep}node_modules${path.sep}`)[0];
    if (root("react") !== root("react-dom/server")) return null;
    const Icon = req(lib)[name];
    return Icon ? { Icon, React: req("react"), server: req("react-dom/server") } : null;
  } catch {
    return null;
  }
}

function load(lib, name) {
  const found = fromOne(projectRequire, lib, name) ?? fromOne(cacheRequire, lib, name);
  if (found) return found;
  const pkg = lib.split("/")[0];
  if (!tried.has(pkg)) {
    tried.add(pkg);
    console.error(`[INFO] Downloading ${pkg}...`);
    fs.mkdirSync(cacheDir, { recursive: true });
    const all = [...new Set(["react", "react-dom", ...tried])].join(" ");
    try {
      execSync(`npm install --no-audit --no-fund --prefix "${cacheDir}" ${all}`, { stdio: ["ignore", "ignore", "inherit"] });
    } catch {}
  }
  return fromOne(cacheRequire, lib, name);
}

// 3. Render each icon to SVG, then turn the SVG into a Compose ImageVector.
function attrs(s) {
  const a = {};
  for (const [, k, v] of s.matchAll(/([\w:-]+)="([^"]*)"/g)) a[k] = v;
  return a;
}

function toPath(tag, a) {
  const n = (k) => Number(a[k] ?? 0);
  const ellipse = (cx, cy, rx, ry) =>
    `M${cx - rx},${cy}a${rx},${ry} 0 1,0 ${2 * rx},0a${rx},${ry} 0 1,0 ${-2 * rx},0Z`;
  if (tag === "path") return a.d;
  if (tag === "circle") return ellipse(n("cx"), n("cy"), n("r"), n("r"));
  if (tag === "ellipse") return ellipse(n("cx"), n("cy"), n("rx"), n("ry"));
  if (tag === "line") return `M${n("x1")},${n("y1")}L${n("x2")},${n("y2")}`;
  if (tag === "polyline" || tag === "polygon")
    return `M${a.points.trim()}${tag === "polygon" ? "Z" : ""}`;
  if (tag === "rect") {
    const [x, y, w, h] = [n("x"), n("y"), n("width"), n("height")];
    const r = Math.min(Number(a.rx ?? a.ry ?? 0), w / 2, h / 2);
    if (!r) return `M${x},${y}h${w}v${h}h${-w}Z`;
    const c = (dx, dy) => `a${r},${r} 0 0 1 ${dx},${dy}`;
    return `M${x + r},${y}h${w - 2 * r}${c(r, r)}v${h - 2 * r}${c(-r, r)}h${2 * r - w}${c(-r, -r)}v${2 * r - h}${c(r, -r)}Z`;
  }
  return null;
}

const BLACK = "androidx.compose.ui.graphics.SolidColor(androidx.compose.ui.graphics.Color.Black)";
const cap = (s) => s[0].toUpperCase() + s.slice(1);

function toKotlin(local, svg) {
  const root = attrs(svg.match(/<svg[^>]*>/)[0]);
  const [, , vw, vh] = (root.viewBox ?? "0 0 24 24").split(/[\s,]+/).map(Number);
  const stack = [root];
  const paths = [];
  for (const [, close, tag, rest, self] of svg.matchAll(/<(\/?)([a-zA-Z]+)([^>]*?)(\/?)>/g)) {
    if (tag === "svg") continue;
    if (close) { if (tag === "g") stack.pop(); continue; }
    const own = attrs(rest);
    const a = { ...stack.at(-1), ...own };
    if (tag === "g") { if (!self) stack.push(a); continue; }
    const d = toPath(tag, own);
    if (!d) continue;
    if (a.transform) console.error(`[WARN] ${local}: transform ignored`);
    const args = [`pathData = androidx.compose.ui.graphics.vector.addPathNodes("${d.replace(/\s+/g, " ")}")`];
    if (a.fill !== "none") args.push(`fill = ${BLACK}`);
    if (a.stroke && a.stroke !== "none") {
      args.push(`stroke = ${BLACK}`, `strokeLineWidth = ${Number(a["stroke-width"] ?? 1)}f`);
      if (a["stroke-linecap"]) args.push(`strokeLineCap = androidx.compose.ui.graphics.StrokeCap.${cap(a["stroke-linecap"])}`);
      if (a["stroke-linejoin"]) args.push(`strokeLineJoin = androidx.compose.ui.graphics.StrokeJoin.${cap(a["stroke-linejoin"])}`);
    }
    if (a["fill-rule"] === "evenodd") args.push("pathFillType = androidx.compose.ui.graphics.PathFillType.EvenOdd");
    paths.push(`            addPath(${args.join(", ")})`);
  }
  return `    val ${local}: androidx.compose.ui.graphics.vector.ImageVector by lazy {
        androidx.compose.ui.graphics.vector.ImageVector.Builder(
            name = "${local}",
            defaultWidth = androidx.compose.ui.unit.Dp(20f),
            defaultHeight = androidx.compose.ui.unit.Dp(20f),
            viewportWidth = ${vw}f,
            viewportHeight = ${vh}f,
        ).apply {
${paths.join("\n")}
        }.build()
    }`;
}

// A question mark in a circle, used when an icon does not exist, so the build still works.
const PLACEHOLDER = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><path d="M9.5 9a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1 .9-1 1.7"/><path d="M12 17h.01"/></svg>';

const out = [];
for (const [local, { lib, name }] of [...wanted].sort()) {
  const found = load(lib, name);
  let svg = PLACEHOLDER;
  if (found) svg = found.server.renderToStaticMarkup(found.React.createElement(found.Icon));
  else console.error(`[WARN] ${name} not found in ${lib}; using a placeholder`);
  out.push(toKotlin(local, svg));
}

const dir = path.join(javaDir, "appicons");
fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(dir, "AppIcons.kt"), `package appicons\n\nobject AppIcons {\n${out.join("\n\n")}\n}\n`);
console.log([...wanted.keys()].join("\n"));
