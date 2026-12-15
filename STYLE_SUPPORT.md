# Styling pipeline: current state and next steps

## Current implementation

`extract_style_props` reads a static `className`/`class` string and applies the supported Tailwind subset to `StyleProps`. It then reads a static inline `style={{ ... }}` object. This is deliberately conservative: unknown utilities are ignored rather than assigned a misleading native meaning.

## To reach reliable cross-project fidelity

### 1. Use the project's own CSS toolchain
Detect `package.json`, `tailwind.config.*`, `postcss.config.*`, CSS entry points and imported CSS. Invoke the source project's Tailwind/PostCSS build (or a compatible processor) to resolve `@apply`, theme tokens, plugins, CSS variables and responsive variants. Do not maintain a hand-written copy of the Tailwind ecosystem.

### 2. Resolve computed styles
Use a browser-compatible CSS engine or a controlled static evaluation pass to resolve selectors, specificity, inheritance, media queries and CSS variables. Capture computed style per rendered element for supported static screens. Runtime-dependent styles need a dynamic IR representation.

### 3. Expand the IR
Represent width/height constraints, min/max sizes, margin/padding per edge, flex direction/wrap/grow/shrink/basis, alignment/justification, grid tracks, typography, gradients, border sides, shadows/elevation, opacity, clipping, transforms, image fit, responsive breakpoints and interaction states. Preserve units and convert them with explicit density/font-scale rules.

### 4. Generate native equivalents
Map the normalized IR to Compose `Modifier`, `Arrangement`, `Alignment`, `Brush`, `Shape`, `TextStyle`, `BorderStroke`, `Shadow` and adaptive window APIs. Where a web feature has no equivalent, emit a warning and a deliberate fallback rather than silently dropping it.

### 5. Validate visually and behaviorally
Generate source screenshots in a browser and native screenshots on Android at matching viewport sizes, then use image-diff/perceptual checks. Add golden tests for common patterns and behavioral tests for navigation, forms, state and accessibility.

## Fidelity contract

“Any TSX” is not a realistic guarantee for a static compiler: TSX can execute arbitrary JavaScript, use browser APIs, fetch data, and depend on third-party components. A practical compiler should maximize supported coverage, report unsupported features precisely, and offer native component adapters for project-specific behavior.
