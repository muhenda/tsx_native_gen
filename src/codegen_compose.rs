use crate::tsx_parser::{ScreenDef, ScreenKind, StyleProps, UiNode, SLOT};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

/// Names of components that other screens can place, such as Navbar.
static COMPONENTS: OnceLock<HashSet<String>> = OnceLock::new();

pub fn sanitize_res_name(raw: &str) -> String {
    let stem = Path::new(raw)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(raw);
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in stem.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "asset_item".to_string()
    } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("img_{trimmed}")
    } else {
        trimmed
    }
}

pub fn copy_project_assets(
    input_base: &Path,
    drawable_dir: &Path,
    referenced_srcs: &[String],
) -> BTreeMap<String, String> {
    let mut asset_map = BTreeMap::new();
    let mut copied_files = HashSet::new();

    let candidate_asset_dirs = [
        input_base.join("assets"),
        input_base.join("public"),
        input_base.join("public").join("assets"),
    ];

    for dir in &candidate_asset_dirs {
        if dir.is_dir() {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
                            let res_name = sanitize_res_name(file_name);
                            let ext = path
                                .extension()
                                .and_then(|e| e.to_str())
                                .map(|e| e.to_ascii_lowercase())
                                .unwrap_or_else(|| "png".to_string());
                            let dest = drawable_dir.join(format!("{res_name}.{ext}"));
                            if fs::copy(&path, &dest).is_ok() {
                                copied_files.insert(file_name.to_string());
                                asset_map.insert(file_name.to_string(), res_name.clone());
                                asset_map.insert(format!("./assets/{file_name}"), res_name.clone());
                                asset_map.insert(format!("assets/{file_name}"), res_name.clone());
                                asset_map.insert(format!("/{file_name}"), res_name);
                            }
                        }
                    }
                }
            }
        }
    }

    for src in referenced_srcs {
        if !asset_map.contains_key(src) {
            let res_name = sanitize_res_name(src);
            asset_map.insert(src.clone(), res_name);
        }
        let direct_path = input_base.join(src.trim_start_matches("./").trim_start_matches('/'));
        if direct_path.is_file() {
            let res_name = asset_map[src].clone();
            let ext = direct_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_else(|| "png".to_string());
            let dest = drawable_dir.join(format!("{res_name}.{ext}"));
            let _ = fs::copy(&direct_path, &dest);
        }
    }

    let _ = copied_files;
    asset_map
}

pub fn escape_kotlin_string(s: &str) -> String {
    let joined = s.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    let s = joined.as_str();
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn rewrite_state_expr(expr: &str) -> String {
    expr.replace("isLogin", "isLoginState")
        .replace("loading", "loadingState")
}

fn append_clickable(mod_expr: String, action: &str) -> String {
    let trimmed = action.trim();
    if trimmed.is_empty() {
        return mod_expr;
    }
    if mod_expr == "Modifier" {
        format!("Modifier.clickable {{ {trimmed} }}")
    } else {
        format!("{mod_expr}.clickable {{ {trimmed} }}")
    }
}

/// Infers a general click action for interactive text/labels (e.g., mode toggles or links).
fn infer_text_click_action(value: &str, dynamic_expr: Option<&str>) -> Option<String> {
    let combined = format!("{} {}", value, dynamic_expr.unwrap_or(""));
    let lower = combined.to_ascii_lowercase();
    if lower.contains("sign up")
        || lower.contains("signup")
        || lower.contains("create account")
        || lower.contains("islogin")
        || lower.contains("setislogin")
    {
        return Some("isLoginState = !isLoginState; authError = null".to_string());
    }
    None
}

fn try_emit_icon_node(tag: &str, _text_fallback: &str, pad: &str) -> Option<String> {
    crate::icons::has(tag).then(|| {
        format!("{pad}androidx.compose.material3.Icon(imageVector = appicons.AppIcons.{tag}, contentDescription = null)")
    })
}

fn build_modifier_expr(style: &StyleProps) -> String {
    let mut parts: Vec<String> = Vec::new();
    if style.fill_max_height {
        parts.push("fillMaxSize()".to_string());
    } else if style.fill_max_width {
        parts.push("fillMaxWidth()".to_string());
    }
    if let Some(max_w) = &style.max_width_dp {
        parts.push(format!("widthIn(max = {max_w}.dp)"));
    }
    if let Some(bg) = &style.bg_color {
        parts.push(format!("background(Color({bg}))"));
    }
    if let Some(rad) = &style.corner_radius_dp {
        parts.push(format!("clip(RoundedCornerShape({rad}.dp))"));
    }
    if let Some(pad) = &style.padding_dp {
        parts.push(format!("padding({pad}.dp)"));
    }
    if parts.is_empty() {
        "Modifier".to_string()
    } else {
        format!("Modifier.{}", parts.join("."))
    }
}

fn emit_children(
    children: &[UiNode],
    indent: usize,
    gap_dp: Option<&str>,
    asset_map: &BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    let count = children.len();
    for (idx, child) in children.iter().enumerate() {
        out.push_str(&emit_compose(child, indent, asset_map));
        out.push('\n');
        if let Some(gap) = gap_dp {
            if idx + 1 < count {
                let pad = "    ".repeat(indent);
                out.push_str(&format!("{pad}Spacer(modifier = Modifier.height({gap}.dp))\n"));
            }
        }
    }
    out
}

pub fn emit_compose(node: &UiNode, indent: usize, asset_map: &BTreeMap<String, String>) -> String {
    let pad = "    ".repeat(indent);
    let inner_pad = "    ".repeat(indent + 1);
    match node {
        UiNode::Column { style, children } => {
            let mod_expr = build_modifier_expr(style);
            let mut out = format!("{pad}Column(modifier = {mod_expr}) {{\n");
            out.push_str(&emit_children(
                children,
                indent + 1,
                style.gap_dp.as_deref(),
                asset_map,
            ));
            out.push_str(&format!("{pad}}}"));
            out
        }
        UiNode::Row { style, children } => {
            let mod_expr = build_modifier_expr(style);
            let mut out = format!("{pad}Row(modifier = {mod_expr}) {{\n");
            out.push_str(&emit_children(
                children,
                indent + 1,
                style.gap_dp.as_deref(),
                asset_map,
            ));
            out.push_str(&format!("{pad}}}"));
            out
        }
        // A <div> lays its children out from top to bottom. A Compose Box would overlap them.
        UiNode::Box { style, children } => {
            let mod_expr = build_modifier_expr(style);
            let mut out = format!("{pad}Column(modifier = {mod_expr}) {{\n");
            out.push_str(&emit_children(
                children,
                indent + 1,
                style.gap_dp.as_deref(),
                asset_map,
            ));
            out.push_str(&format!("{pad}}}"));
            out
        }
        // The frame around every page scrolls, and Compose cannot nest scrolling columns.
        UiNode::ScrollColumn { style, children } => {
            let mod_expr = build_modifier_expr(style);
            let mut out = format!("{pad}Column(modifier = {mod_expr}) {{\n");
            out.push_str(&emit_children(
                children,
                indent + 1,
                style.gap_dp.as_deref(),
                asset_map,
            ));
            out.push_str(&format!("{pad}}}"));
            out
        }
        UiNode::Card { style, children } => {
            let mod_expr = build_modifier_expr(style);
            let mut out = format!("{pad}Card(modifier = {mod_expr}) {{\n");
            out.push_str(&emit_children(
                children,
                indent + 1,
                style.gap_dp.as_deref(),
                asset_map,
            ));
            out.push_str(&format!("{pad}}}"));
            out
        }
        UiNode::Fragment(children) => {
            let mut out = format!("{pad}Column {{\n");
            out.push_str(&emit_children(children, indent + 1, None, asset_map));
            out.push_str(&format!("{pad}}}"));
            out
        }
        UiNode::Spacer { size_dp } => {
            format!("{pad}Spacer(modifier = Modifier.height({size_dp}.dp))")
        }
        UiNode::Text { value, dynamic_expr, style } => {
            let mut mod_expr = build_modifier_expr(style);
            if let Some(click_action) = infer_text_click_action(value, dynamic_expr.as_deref()) {
                mod_expr = append_clickable(mod_expr, &click_action);
            }
            let text_arg = dynamic_expr
                .as_deref()
                .map(rewrite_state_expr)
                .unwrap_or_else(|| format!("\"{}\"", escape_kotlin_string(value)));
            let mut extra_params = Vec::new();
            if let Some(c) = &style.text_color {
                extra_params.push(format!("color = Color({c})"));
            }
            if let Some(fs) = &style.font_size_sp {
                extra_params.push(format!("fontSize = {fs}.sp"));
            }
            if style.is_bold {
                extra_params.push("fontWeight = FontWeight.Bold".to_string());
            }
            let extra = if extra_params.is_empty() {
                String::new()
            } else {
                format!(", {}", extra_params.join(", "))
            };
            format!("{pad}Text(text = {text_arg}, modifier = {mod_expr}{extra})")
        }
        UiNode::TextField { placeholder, field_kind, style } => {
            let is_email = field_kind.eq_ignore_ascii_case("email") || placeholder.contains('@');
            let is_password = field_kind.eq_ignore_ascii_case("password");
            let vis_param = if is_password {
                format!("\n{inner_pad}visualTransformation = PasswordVisualTransformation(),")
            } else {
                String::new()
            };
            let var_name = if is_email { "emailInput" } else { "passwordInput" };
            let field_mod = style
                .bg_color
                .as_deref()
                .map(|bg| {
                    let rad = style.corner_radius_dp.as_deref().unwrap_or("12");
                    format!("Modifier.fillMaxWidth().background(Color({bg}), RoundedCornerShape({rad}.dp))")
                })
                .unwrap_or_else(|| "Modifier.fillMaxWidth()".to_string());
            let txt_color = style.text_color.as_deref().unwrap_or("0xFF000000");
            format!(
                "{pad}OutlinedTextField(\n\
                 {inner_pad}value = {var_name},\n\
                 {inner_pad}onValueChange = {{ {var_name} = it; authError = null }},\n\
                 {inner_pad}placeholder = {{ Text(\"{}\") }},\n\
                 {inner_pad}singleLine = true,{vis_param}\n\
                 {inner_pad}colors = OutlinedTextFieldDefaults.colors(focusedTextColor = Color({txt_color}), unfocusedTextColor = Color({txt_color})),\n\
                 {inner_pad}modifier = {field_mod}\n\
                 {pad})",
                escape_kotlin_string(placeholder)
            )
        }
        UiNode::Button {
            label,
            dynamic_label,
            navigate_to,
            uses_firebase_auth,
            on_click,
            style,
        } => {
            let mod_expr = build_modifier_expr(style);
            let btn_label = dynamic_label
                .as_deref()
                .map(rewrite_state_expr)
                .unwrap_or_else(|| {
                    format!(
                        "\"{}\"",
                        escape_kotlin_string(if label.is_empty() { "Submit" } else { label })
                    )
                });
            let combined_label = format!("{} {}", label, dynamic_label.as_deref().unwrap_or(""));
            let is_auth_toggle = !*uses_firebase_auth
                && (combined_label.contains("Sign Up")
                    || combined_label.contains("sign up")
                    || combined_label.contains("Login")
                    || combined_label.contains("Create Account"));

            let action = if let Some(explicit) = on_click {
                explicit.clone()
            } else if *uses_firebase_auth {
                "if (emailInput.isNotBlank() && passwordInput.isNotBlank()) { loadingState = true; authError = null; val auth = FirebaseAuth.getInstance(); if (isLoginState) { auth.signInWithEmailAndPassword(emailInput.trim(), passwordInput).addOnCompleteListener { task -> loadingState = false; if (!task.isSuccessful) authError = task.exception?.localizedMessage ?: \"Authentication failed\" } } else { auth.createUserWithEmailAndPassword(emailInput.trim(), passwordInput).addOnCompleteListener { task -> loadingState = false; if (!task.isSuccessful) authError = task.exception?.localizedMessage ?: \"Sign up failed\" } } }".to_string()
            } else if is_auth_toggle {
                "isLoginState = !isLoginState; authError = null".to_string()
            } else {
                match navigate_to {
                    Some(route) => format!("onNavigate(\"{}\")", escape_kotlin_string(route)),
                    None => String::new(),
                }
            };
            let btn_colors = match (&style.bg_color, &style.text_color) {
                (Some(bg), Some(fg)) => format!(
                    ", colors = ButtonDefaults.buttonColors(containerColor = Color({bg}), contentColor = Color({fg}))"
                ),
                (Some(bg), None) => {
                    format!(", colors = ButtonDefaults.buttonColors(containerColor = Color({bg}))")
                }
                _ => String::new(),
            };
            format!(
                "{pad}Button(onClick = {{ {action} }}, modifier = {mod_expr}{btn_colors}) {{\n{inner_pad}Text(text = {btn_label})\n{pad}}}"
            )
        }
        UiNode::Image { src, alt, style } => {
            let res_name = asset_map
                .get(src)
                .cloned()
                .unwrap_or_else(|| sanitize_res_name(src));
            let mod_expr = build_modifier_expr(style);
            format!(
                "{pad}Image(\n{inner_pad}painter = painterResource(id = R.drawable.{res_name}),\n{inner_pad}contentDescription = \"{}\",\n{inner_pad}modifier = {mod_expr}\n{pad})",
                escape_kotlin_string(alt)
            )
        }
        UiNode::BottomNav { .. } => {
            format!("{pad}// BottomNav is rendered in AppNav scaffold")
        }
        UiNode::Custom {
            tag,
            text_fallback,
            children,
        } => {
            if tag == SLOT {
                return format!("{pad}content()");
            }
            if COMPONENTS.get().is_some_and(|names| names.contains(tag)) {
                return format!("{pad}{tag}(onNavigate = onNavigate)");
            }
            if let Some(icon_code) = try_emit_icon_node(tag, text_fallback, &pad) {
                return icon_code;
            }
            let mut mod_expr = "Modifier".to_string();
            if let Some(click_action) = infer_text_click_action(text_fallback, None) {
                mod_expr = append_clickable(mod_expr, &click_action);
            }
            let mut out = format!("{pad}// Fallback container for <{tag}>\n{pad}Column(modifier = {mod_expr}) {{\n");
            if !text_fallback.is_empty() {
                out.push_str(&format!(
                    "{inner_pad}Text(text = \"{}\")\n",
                    escape_kotlin_string(text_fallback)
                ));
            }
            out.push_str(&emit_children(children, indent + 1, None, asset_map));
            out.push_str(&format!("{pad}}}"));
            out
        }
    }
}

fn has_slot(node: &UiNode) -> bool {
    match node {
        UiNode::Custom { tag, children, .. } => tag == SLOT || children.iter().any(has_slot),
        UiNode::Column { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Box { children, .. }
        | UiNode::ScrollColumn { children, .. }
        | UiNode::Card { children, .. }
        | UiNode::Fragment(children) => children.iter().any(has_slot),
        _ => false,
    }
}

/// Unwraps <html>, <body>, providers and <main>, so Navbar, content and Footer sit side by side.
fn flatten_layout<'a>(node: &'a UiNode, out: &mut Vec<&'a UiNode>) {
    match node {
        UiNode::Custom { tag, children, .. } if tag != SLOT && has_slot(node) => {
            children.iter().for_each(|c| flatten_layout(c, out));
        }
        UiNode::Column { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Box { children, .. }
        | UiNode::ScrollColumn { children, .. }
        | UiNode::Card { children, .. }
        | UiNode::Fragment(children)
            if has_slot(node) =>
        {
            children.iter().for_each(|c| flatten_layout(c, out));
        }
        _ => out.push(node),
    }
}

/// What comes before {children} stays on top; the page and what follows it scroll.
fn emit_frame(root: &UiNode, asset_map: &BTreeMap<String, String>) -> String {
    let mut parts = Vec::new();
    flatten_layout(root, &mut parts);
    let slot = parts.iter().position(|n| has_slot(n));
    let (top, rest) = parts.split_at(slot.unwrap_or(0));

    let mut out = String::from("    Column(modifier = Modifier.fillMaxSize()) {\n");
    for node in top {
        out.push_str(&emit_compose(node, 2, asset_map));
        out.push('\n');
    }
    out.push_str("        Column(modifier = Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())) {\n");
    if slot.is_none() {
        out.push_str("            content()\n");
    }
    for node in rest {
        out.push_str(&emit_compose(node, 3, asset_map));
        out.push('\n');
    }
    out.push_str("        }\n    }");
    out
}

/// Collects the pages that links inside a screen or component lead to.
fn link_targets(node: &UiNode, out: &mut HashSet<String>) {
    match node {
        UiNode::Button { navigate_to: Some(route), .. } => {
            out.insert(route.clone());
        }
        UiNode::Column { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Box { children, .. }
        | UiNode::ScrollColumn { children, .. }
        | UiNode::Card { children, .. }
        | UiNode::Fragment(children)
        | UiNode::Custom { children, .. } => {
            children.iter().for_each(|c| link_targets(c, out));
        }
        _ => {}
    }
}

pub fn generate_screen_kt(
    screen: &ScreenDef,
    package_name: &str,
    asset_map: &BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("package {package_name}.screens\n\n"));
    out.push_str("import androidx.compose.foundation.Image\n");
    out.push_str("import androidx.compose.foundation.background\n");
    out.push_str("import androidx.compose.foundation.clickable\n");
    out.push_str("import androidx.compose.foundation.layout.Box\n");
    out.push_str("import androidx.compose.foundation.layout.Column\n");
    out.push_str("import androidx.compose.foundation.layout.Row\n");
    out.push_str("import androidx.compose.foundation.layout.Spacer\n");
    out.push_str("import androidx.compose.foundation.layout.fillMaxSize\n");
    out.push_str("import androidx.compose.foundation.layout.fillMaxWidth\n");
    out.push_str("import androidx.compose.foundation.layout.height\n");
    out.push_str("import androidx.compose.foundation.layout.padding\n");
    out.push_str("import androidx.compose.foundation.layout.widthIn\n");
    out.push_str("import androidx.compose.foundation.rememberScrollState\n");
    out.push_str("import androidx.compose.foundation.shape.RoundedCornerShape\n");
    out.push_str("import androidx.compose.foundation.verticalScroll\n");
    out.push_str("import androidx.compose.material3.Button\n");
    out.push_str("import androidx.compose.material3.ButtonDefaults\n");
    out.push_str("import androidx.compose.material3.Card\n");
    out.push_str("import androidx.compose.material3.Icon\n");
    out.push_str("import androidx.compose.material3.OutlinedTextField\n");
    out.push_str("import androidx.compose.material3.OutlinedTextFieldDefaults\n");
    out.push_str("import androidx.compose.material3.Text\n");
    out.push_str("import androidx.compose.runtime.Composable\n");
    out.push_str("import androidx.compose.runtime.getValue\n");
    out.push_str("import androidx.compose.runtime.mutableStateOf\n");
    out.push_str("import androidx.compose.runtime.remember\n");
    out.push_str("import androidx.compose.runtime.setValue\n");
    out.push_str("import androidx.compose.ui.Modifier\n");
    out.push_str("import androidx.compose.ui.draw.clip\n");
    out.push_str("import androidx.compose.ui.graphics.Color\n");
    out.push_str("import androidx.compose.ui.res.painterResource\n");
    out.push_str("import androidx.compose.ui.text.font.FontWeight\n");
    out.push_str("import androidx.compose.ui.text.input.PasswordVisualTransformation\n");
    out.push_str("import androidx.compose.ui.unit.dp\n");
    out.push_str("import androidx.compose.ui.unit.sp\n");
    out.push_str(&format!("import {package_name}.R\n"));
    out.push_str("import com.google.firebase.auth.FirebaseAuth\n\n");

    if screen.kind == ScreenKind::Layout {
        let body = emit_frame(&screen.root, asset_map);
        out.push_str(&format!(
            "@Composable\nfun {}(onNavigate: (String) -> Unit, content: @Composable () -> Unit) {{\n{body}\n}}\n",
            screen.component_name
        ));
    } else {
        let mut body_out = emit_compose(&screen.root, 1, asset_map);
        let needs_auth_state = body_out.contains("isLoginState")
            || body_out.contains("emailInput")
            || body_out.contains("passwordInput")
            || body_out.contains("loadingState")
            || body_out.contains("authError");

        out.push_str(&format!(
            "@Composable\nfun {}(onNavigate: (String) -> Unit) {{\n",
            screen.component_name
        ));
        let mut declared = HashSet::new();
        for state in &screen.state_vars {
            if declared.insert(state.name.clone()) {
                out.push_str(&format!(
                    "    var {} by remember {{ mutableStateOf({}) }}\n",
                    state.name, state.initial_kotlin
                ));
            }
        }
        if needs_auth_state {
            for (name, initial) in [
                ("isLoginState", "true"),
                ("emailInput", "\"\""),
                ("passwordInput", "\"\""),
                ("loadingState", "false"),
                ("authError", "null as String?"),
            ] {
                if declared.insert(name.to_string()) {
                    out.push_str(&format!(
                        "    var {name} by remember {{ mutableStateOf({initial}) }}\n"
                    ));
                }
            }
            body_out.push_str("\n    authError?.let { errMsg -> Text(text = errMsg, color = Color(0xFFFF6B6B), modifier = Modifier.padding(top = 8.dp)) }");
        }
        out.push_str(&body_out);
        out.push_str("\n}\n");
    }

    out
}

pub fn generate_app_nav_kt(screens: &[ScreenDef], package_name: &str) -> String {
    let pages: Vec<&ScreenDef> = screens.iter().filter(|s| s.kind == ScreenKind::Page).collect();
    let start_route = pages
        .iter()
        .find(|s| s.route == "home")
        .or_else(|| pages.first())
        .map(|s| s.route.clone())
        .unwrap_or_else(|| "home".to_string());

    let mut route_branches = String::new();
    let mut fallback = "Text(\"No screens\")".to_string();
    for page in &pages {
        let call = format!("{}(onNavigate = navigate)", page.component_name);
        if page.route == start_route {
            fallback = call.clone();
        }
        // "vote/{id}" matches every address that starts with "vote/".
        let condition = match page.route.split_once('{') {
            Some((prefix, _)) => format!("currentRoute.startsWith(\"{}\")", escape_kotlin_string(prefix)),
            None => format!("currentRoute == \"{}\"", escape_kotlin_string(&page.route)),
        };
        route_branches.push_str(&format!("            {condition} -> {call}\n"));
    }

    // If the Navbar and Footer give no usable links (for example, links made with .map),
    // add a simple menu so every page can still be reached.
    let mut targets = HashSet::new();
    screens
        .iter()
        .filter(|s| s.kind != ScreenKind::Page)
        .for_each(|s| link_targets(&s.root, &mut targets));
    let reachable = pages
        .iter()
        .filter(|p| targets.contains(&p.route) || (p.route == "home" && targets.contains("")))
        .count();
    let mut menu = String::new();
    if reachable < 2 && pages.len() > 1 {
        menu.push_str("        Row(modifier = Modifier.horizontalScroll(rememberScrollState())) {\n");
        for page in pages.iter().filter(|p| !p.route.contains('{')) {
            let label = if page.route == "home" {
                "Home".to_string()
            } else {
                page.title.trim_end_matches("Page").to_string()
            };
            menu.push_str(&format!(
                "            TextButton(onClick = {{ navigate(\"{}\") }}) {{ Text(\"{}\") }}\n",
                escape_kotlin_string(&page.route),
                escape_kotlin_string(&label)
            ));
        }
        menu.push_str("        }\n");
    }

    let content = match screens.iter().find(|s| s.kind == ScreenKind::Layout) {
        Some(layout) => format!(
            "        {}(onNavigate = navigate) {{\n{menu}        Page(currentRoute, navigate)\n        }}\n",
            layout.component_name
        ),
        None => format!(
            "{menu}        Column(modifier = Modifier.verticalScroll(rememberScrollState())) {{ Page(currentRoute, navigate) }}\n"
        ),
    };

    format!(
        "package {package_name}.navigation\n\n\
         import androidx.activity.compose.BackHandler\n\
         import androidx.compose.foundation.horizontalScroll\n\
         import androidx.compose.foundation.layout.Column\n\
         import androidx.compose.foundation.layout.Row\n\
         import androidx.compose.foundation.layout.padding\n\
         import androidx.compose.foundation.rememberScrollState\n\
         import androidx.compose.foundation.verticalScroll\n\
         import androidx.compose.material3.Scaffold\n\
         import androidx.compose.material3.Text\n\
         import androidx.compose.material3.TextButton\n\
         import androidx.compose.runtime.Composable\n\
         import androidx.compose.runtime.getValue\n\
         import androidx.compose.runtime.key\n\
         import androidx.compose.runtime.mutableStateOf\n\
         import androidx.compose.runtime.remember\n\
         import androidx.compose.runtime.setValue\n\
         import androidx.compose.ui.Modifier\n\
         import {package_name}.screens.*\n\n\
         @Composable\n\
         private fun Page(currentRoute: String, navigate: (String) -> Unit) {{\n\
         \x20   when {{\n\
         {route_branches}            else -> {fallback}\n\
         \x20   }}\n\
         }}\n\n\
         @Composable\n\
         fun AppNav() {{\n\
         \x20   var currentRoute by remember {{ mutableStateOf(\"{start}\") }}\n\
         \x20   val navigate: (String) -> Unit = {{ target ->\n\
         \x20       currentRoute = target.substringBefore('?').substringBefore('#').trim('/').ifEmpty {{ \"home\" }}\n\
         \x20   }}\n\
         \x20   BackHandler(enabled = currentRoute != \"{start}\") {{ currentRoute = \"{start}\" }}\n\n\
         \x20   Scaffold {{ innerPadding ->\n\
         \x20       Column(modifier = Modifier.padding(innerPadding)) {{\n\
         \x20           key(currentRoute) {{\n\
         {content}\
         \x20           }}\n\
         \x20       }}\n\
         \x20   }}\n\
         }}\n",
        start = escape_kotlin_string(&start_route)
    )
}

pub fn generate_main_activity_kt(package_name: &str) -> String {
    format!(
        "package {package_name}\n\n\
         import android.os.Bundle\n\
         import androidx.activity.ComponentActivity\n\
         import androidx.activity.compose.setContent\n\
         import {package_name}.navigation.AppNav\n\n\
         class MainActivity : ComponentActivity() {{\n\
             override fun onCreate(savedInstanceState: Bundle?) {{\n\
                 super.onCreate(savedInstanceState)\n\
                 setContent {{\n\
                     AppNav()\n\
                 }}\n\
             }}\n\
         }}\n"
    )
}

pub fn emit_compose_files(
    project_dir: &Path,
    package_name: &str,
    screens: &[ScreenDef],
    input_base: &Path,
    referenced_assets: &[String],
) {
    let app_main = project_dir.join("app").join("src").join("main");
    let mut java_pkg = app_main.join("java");
    for seg in package_name.split('.') {
        java_pkg = java_pkg.join(seg);
    }
    let screens_dir = java_pkg.join("screens");
    let nav_dir = java_pkg.join("navigation");
    let drawable_dir = app_main.join("res").join("drawable");

    fs::create_dir_all(&screens_dir).expect("Failed to create screens directory");
    fs::create_dir_all(&nav_dir).expect("Failed to create navigation directory");
    fs::create_dir_all(&drawable_dir).expect("Failed to create drawable directory");

    let asset_map = copy_project_assets(input_base, &drawable_dir, referenced_assets);

    let _ = COMPONENTS.set(
        screens
            .iter()
            .filter(|s| s.kind == ScreenKind::Component)
            .map(|s| s.component_name.clone())
            .collect(),
    );

    for screen in screens {
        let screen_kt = generate_screen_kt(screen, package_name, &asset_map);
        let screen_file = screens_dir.join(format!("{}.kt", screen.component_name));
        fs::write(&screen_file, screen_kt).expect("Failed to write screen .kt file");
        println!("Generated {}", screen_file.display());
    }

    let app_nav_file = nav_dir.join("AppNav.kt");
    fs::write(&app_nav_file, generate_app_nav_kt(screens, package_name))
        .expect("Failed to write AppNav.kt");
    println!("Generated {}", app_nav_file.display());

    let main_activity_file = java_pkg.join("MainActivity.kt");
    fs::write(&main_activity_file, generate_main_activity_kt(package_name))
        .expect("Failed to write MainActivity.kt");
    println!("Generated {}", main_activity_file.display());
}
