# TSX Native Generator

## Download & Run (No Rust Required)

Get the latest archive for your OS from the [GitHub Releases](https://github.com/muhenda/tsx_native_gen/releases) page:

- **Windows (x64):** Extract `tsx_native_gen-windows-x64.zip` and run `.\tsx_native_gen.exe --help` in PowerShell.
- **Linux (x64):** Run `tar -xzf tsx_native_gen-linux-x64.tar.gz && chmod +x tsx_native_gen && ./tsx_native_gen --help`.
- **macOS (Apple Silicon / Intel):** Extract your `.tar.gz` archive, run `chmod +x tsx_native_gen`, and run `./tsx_native_gen --help`.

Rust-based TSX parser and Kotlin/Jetpack Compose project generator.

## What it does today

- Parses `.tsx` files using Oxc and discovers screens/components.
- Extracts simple literal `useState` declarations (`boolean`, string, integer and float) into Compose `remember { mutableStateOf(...) }` state.
- Preserves supported inline `onClick` / `onPress` handlers on native buttons, including simple setter assignments, unary operations, arithmetic/comparison/logical expressions and recognized navigation calls.
- Translates simple dynamic text expressions that reference state or use supported operators.
- Generates a native Android project using Jetpack Compose (not a WebView).
- Supports the project's native UI tags and a subset of HTML-like JSX tags.
- Copies local image assets into Android drawable resources.
- Translates a limited static styling subset: inline style objects and common static Tailwind utilities.

## Build

Install Rust (stable) and ensure `cargo` is on PATH:

```powershell
cargo build --release
```

Run the CLI:

```powershell
cargo run --release -- --help
```

Use the command options printed by the CLI for your input folder and output folder.

## Styling support in this revision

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

## Important limitations (do not assume browser parity)

This is not yet a universal React/CSS compiler. Unsupported or dynamic constructs may be skipped or approximated. In particular:
- imported CSS files, CSS modules, styled-components and Emotion are not yet evaluated
- Tailwind variants (`sm:`, `md:`, `hover:`, `dark:`), arbitrary values, plugins and config/theme extensions are not fully implemented
- dynamic `className` expressions and computed style objects are not fully evaluated
- Only simple literal `useState` initializers are extracted. State is currently collected per source file rather than per component scope; complex initializers, updater callbacks, `useEffect`, context, async data and most arbitrary handlers are not translated generically.
- Controlled input bindings (`value`/`onChange`), full JSX conditional rendering, mapped lists and arbitrary callback bodies are not yet implemented end-to-end.
- The current rule recorder catalogs heuristic tag/class mappings; it is not yet a verified internet/AI learning engine. Never treat those heuristic entries as tested translations.
- browser-only CSS (filters, complex gradients, pseudo-elements, advanced grid, animations and DOM positioning) needs explicit native equivalents

Always inspect the generated Kotlin and build/test the Android project. A successful TSX parse does not guarantee semantic equivalence or a successful Android build.

## Recommended compiler architecture for full fidelity

1. Resolve the complete TS/TSX dependency graph with TypeScript/Next.js path aliases.
2. Parse TSX into a framework-neutral UI intermediate representation (IR), preserving component boundaries, props, conditions, loops, event bindings and source locations.
3. Resolve styles before code generation: evaluate static inline objects, import CSS/CSS modules, process PostCSS/Tailwind with the source project's actual `tailwind.config`, theme and plugins, and compute the winning cascade.
4. Normalize web CSS into a platform-neutral style IR (layout, dimensions, spacing, typography, color/brush, borders, shape, elevation, image scale, responsive rules and interaction states).
5. Lower the UI IR and style IR into Jetpack Compose, with explicit diagnostics for unsupported web-only behavior.
6. Compile the generated Android project, run screenshot tests at multiple screen sizes, compare against source browser screenshots, and iterate.

For best source-style fidelity, run the real Tailwind/PostCSS pipeline on the original project rather than trying to recreate all Tailwind parsing with regular expressions. The native backend should consume the resulting resolved style IR.


## Current implementation boundary

This revision adds a first connected state/event path, not full React compatibility:
- `ScreenDef.state_vars` carries simple file-discovered state declarations.
- `UiNode::Button.on_click` retains supported explicit click handlers.
- The Compose backend emits discovered state declarations and prefers explicit click actions over text-based login guesses.
- The parser still needs component-scope analysis, typed expression IR, controlled input bindings, correct conditional/list lowering, dependency resolution and comprehensive diagnostics.

See `IMPLEMENTATION_STATUS.md` and `LEARNING_ENGINE.md` for the remaining roadmap and the required verification rules.

