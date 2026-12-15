# TSX Native Generator ⚡

[![Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](https://www.rust-lang.org/)
[![Android](https://img.shields.io/badge/Android-Jetpack%20Compose-3DDC84.svg)](https://developer.android.com/jetpack/compose)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20macOS-blue.svg)](https://github.com/muhenda/tsx_native_gen/releases)

**Write TSX. Get a real native Android app. No WebView.**

Turn your `.tsx` screens into a Jetpack Compose project — with real `remember { mutableStateOf(...) }` state, real `onClick` handlers, and real native UI.

> Built in Rust. Parses TSX with Oxc. Generates Kotlin.

### ⭐ If this helps you, please Star it — it helps more devs find it.

---

## Download & Run (No Rust Required)

Get the latest archive for your OS from the [GitHub Releases](https://github.com/muhenda/tsx_native_gen/releases) page:

### Windows (x64)

1. Download `tsx_native_gen-windows-x64.zip` from Releases
2. Extract it
3. Open PowerShell in that folder and run:

```powershell
.\tsx_native_gen.exe --help
```

### Linux (x64)

```bash
tar -xzf tsx_native_gen-linux-x64.tar.gz
chmod +x tsx_native_gen
./tsx_native_gen --help
```

### macOS (Apple Silicon / Intel)

1. Download your `.tar.gz` archive from Releases
2. Extract it
3. Run:

```bash
chmod +x tsx_native_gen
./tsx_native_gen --help
```

---

## Quick Example

*Input — `Home.tsx`:*

```tsx
export default function Home() {
  const [count, setCount] = useState(0);
  return (
    <div className="p-4 bg-white">
      <p className="text-2xl font-bold">Count: {count}</p>
      <button onClick={() => setCount(count + 1)}>Add</button>
    </div>
  )
}
```

*Output — Kotlin / Jetpack Compose:*

```kotlin
var count by remember { mutableStateOf(0) }

Column(modifier = Modifier.padding(16.dp).background(Color.White)) {
  Text(text = "Count: $count", fontSize = 24.sp, fontWeight = FontWeight.Bold)
  Button(onClick = { count = count + 1 }) {
    Text("Add")
  }
}
```

No WebView. No browser. Real native components.

---

## What It Does Today

- Parses `.tsx` files using Oxc and discovers screens/components.
- Extracts simple literal `useState` declarations (`boolean`, string, integer and float) into Compose `remember { mutableStateOf(...) }` state.
- Preserves supported inline `onClick` / `onPress` handlers on native buttons, including simple setter assignments, unary operations, arithmetic/comparison/logical expressions and recognized navigation calls.
- Translates simple dynamic text expressions that reference state or use supported operators.
- Generates a native Android project using Jetpack Compose (not a WebView).
- Supports the project's native UI tags and a subset of HTML-like JSX tags.
- Copies local image assets into Android drawable resources.
- Translates a limited static styling subset: inline style objects and common static Tailwind utilities.

---

## Build From Source

Install Rust (stable) and ensure `cargo` is on PATH:

```bash
cargo build --release
```

Run the CLI:

```bash
cargo run --release -- --help
```

Use the command options printed by the CLI for your input folder and output folder.

---

## Styling Support In This Revision

The parser now recognizes common static Tailwind utilities for:

- background and text colors from the supported palette
- `p-*`, `gap-*`
- `rounded-*`
- `text-xs` through `text-5xl`
- `font-medium`, `font-semibold`, `font-bold`
- `text-center`, `w-full`, `h-full`, `h-screen`, `min-h-screen`
- common `max-w-*` sizes

Static inline style objects continue to support the properties implemented in `src/tsx_parser.rs`.
Inline style values are applied after Tailwind values, so they take precedence where both map to the same native property.

---

## Important Limitations (Do Not Assume Browser Parity)

This is not yet a universal React/CSS compiler. Unsupported or dynamic constructs may be skipped or approximated. In particular:

- imported CSS files, CSS modules, styled-components and Emotion are not yet evaluated
- Tailwind variants (`sm:`, `md:`, `hover:`, `dark:`), arbitrary values, plugins and config/theme extensions are not fully implemented
- dynamic `className` expressions and computed style objects are not fully evaluated
- Only simple literal `useState` initializers are extracted. State is currently collected per source file rather than per component scope; complex initializers, updater callbacks, `useEffect`, context, async data and most arbitrary handlers are not translated generically.
- Controlled input bindings (`value`/`onChange`), full JSX conditional rendering, mapped lists and arbitrary callback bodies are not yet implemented end-to-end.
- The current rule recorder catalogs heuristic tag/class mappings; it is not yet a verified internet/AI learning engine. Never treat those heuristic entries as tested translations.
- browser-only CSS (filters, complex gradients, pseudo-elements, advanced grid, animations and DOM positioning) needs explicit native equivalents

Always inspect the generated Kotlin and build/test the Android project. A successful TSX parse does not guarantee semantic equivalence or a successful Android build.

---

## Recommended Compiler Architecture For Full Fidelity

1. Resolve the complete TS/TSX dependency graph with TypeScript/Next.js path aliases.
2. Parse TSX into a framework-neutral UI intermediate representation (IR), preserving component boundaries, props, conditions, loops, event bindings and source locations.
3. Resolve styles before code generation: evaluate static inline objects, import CSS/CSS modules, process PostCSS/Tailwind with the source project's actual `tailwind.config`, theme and plugins, and compute the winning cascade.
4. Normalize web CSS into a platform-neutral style IR (layout, dimensions, spacing, typography, color/brush, borders, shape, elevation, image scale, responsive rules and interaction states).
5. Lower the UI IR and style IR into Jetpack Compose, with explicit diagnostics for unsupported web-only behavior.
6. Compile the generated Android project, run screenshot tests at multiple screen sizes, compare against source browser screenshots, and iterate.

For best source-style fidelity, run the real Tailwind/PostCSS pipeline on the original project rather than trying to recreate all Tailwind parsing with regular expressions. The native backend should consume the resulting resolved style IR.

---

## Current Implementation Boundary

This revision adds a first connected state/event path, not full React compatibility:

- `ScreenDef.state_vars` carries simple file-discovered state declarations.
- `UiNode::Button.on_click` retains supported explicit click handlers.
- The Compose backend emits discovered state declarations and prefers explicit click actions over text-based login guesses.
- The parser still needs component-scope analysis, typed expression IR, controlled input bindings, correct conditional/list lowering, dependency resolution and comprehensive diagnostics.

See `IMPLEMENTATION_STATUS.md` and `LEARNING_ENGINE.md` for the remaining roadmap and the required verification rules.

---

## Clone

```bash
git clone https://github.com/muhenda/tsx_native_gen.git
cd tsx_native_gen
cargo build --release
```

## Contributing

PRs welcome. Please keep it honest — if a feature is not yet fully implemented, mark it as such in docs. Do not claim browser parity where it does not exist.

## License

MIT — see `LICENSE` file.

---

Built by [@muhenda](https://github.com/muhenda)
If you use it, please ⭐ Star it — https://github.com/muhenda/tsx_native_gen