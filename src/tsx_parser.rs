use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, ArrowFunctionBody, ArrowFunctionExpression, CallExpression,
    ExportDefaultDeclarationKind, Expression, JSXAttributeItem, JSXAttributeName,
    JSXAttributeValue, JSXChild, JSXElement, JSXElementName, JSXExpression, Statement,
    VariableDeclarationKind,
};
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct StyleProps {
    pub padding_dp: Option<String>,
    pub gap_dp: Option<String>,
    pub fill_max_width: bool,
    pub fill_max_height: bool,
    pub bg_color: Option<String>,
    pub text_color: Option<String>,
    pub border_color: Option<String>,
    pub corner_radius_dp: Option<String>,
    pub max_width_dp: Option<String>,
    pub font_size_sp: Option<String>,
    pub is_bold: bool,
    pub center_align: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LearnedRules {
    pub tags: Vec<String>,
    pub classes: Vec<String>,
}

#[allow(dead_code)] // kept for <BottomNav>
#[derive(Debug, Clone)]
pub struct NavTab {
    pub label: String,
    pub route: String,
}

#[derive(Debug, Clone)]
pub enum UiNode {
    Column {
        style: StyleProps,
        children: Vec<UiNode>,
    },
    Row {
        style: StyleProps,
        children: Vec<UiNode>,
    },
    Box {
        style: StyleProps,
        children: Vec<UiNode>,
    },
    ScrollColumn {
        style: StyleProps,
        children: Vec<UiNode>,
    },
    Card {
        style: StyleProps,
        children: Vec<UiNode>,
    },
    Fragment(Vec<UiNode>),
    Spacer {
        size_dp: String,
    },
    Text {
        value: String,
        dynamic_expr: Option<String>,
        style: StyleProps,
    },
    TextField {
        placeholder: String,
        field_kind: String,
        style: StyleProps,
    },
    Button {
        label: String,
        dynamic_label: Option<String>,
        navigate_to: Option<String>,
        uses_firebase_auth: bool,
        on_click: Option<String>,
        style: StyleProps,
    },
    Image {
        src: String,
        alt: String,
        style: StyleProps,
    },
    BottomNav {
        #[allow(dead_code)]
        items: Vec<NavTab>,
    },
    Custom {
        tag: String,
        text_fallback: String,
        children: Vec<UiNode>,
    },
}

/// Marks where `{children}` sits inside a layout.
pub const SLOT: &str = "{children}";

/// What a component is, following the Next.js folder structure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScreenKind {
    Page,
    Layout,
    Component,
}

#[derive(Debug, Clone)]
pub struct StateVar {
    pub name: String,
    pub initial_kotlin: String,
}

#[derive(Debug, Clone)]
pub struct ScreenDef {
    pub kind: ScreenKind,
    pub component_name: String,
    pub route: String,
    pub title: String,
    pub root: UiNode,
    pub state_vars: Vec<StateVar>,
}

pub fn to_pascal_identifier(raw: &str) -> String {
    let mut out = String::new();
    let mut capitalize_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                out.extend(ch.to_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("Screen{out}")
    } else {
        out
    }
}

fn to_route_key(name: &str) -> String {
    let cleaned = name.trim_end_matches("Screen");
    let mut route = String::new();
    for (i, ch) in cleaned.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                route.push('_');
            }
            route.push(ch.to_ascii_lowercase());
        } else {
            route.push(ch.to_ascii_lowercase());
        }
    }
    if route.is_empty() {
        "home".to_string()
    } else {
        route
    }
}

fn jsx_element_name(name: &JSXElementName<'_>) -> String {
    match name {
        JSXElementName::Identifier(ident) => ident.name.as_str().to_string(),
        JSXElementName::IdentifierReference(ident) => ident.name.as_str().to_string(),
        JSXElementName::MemberExpression(member) => {
            format!(
                "{}.{}",
                jsx_member_root(&member.object),
                member.property.name.as_str()
            )
        }
        JSXElementName::NamespacedName(ns) => {
            format!(
                "{}:{}",
                ns.namespace.name.as_str(),
                ns.name.name.as_str()
            )
        }
        JSXElementName::ThisExpression(_) => "this".to_string(),
    }
}

fn jsx_member_root(expr: &oxc_ast::ast::JSXMemberExpressionObject<'_>) -> String {
    match expr {
        oxc_ast::ast::JSXMemberExpressionObject::IdentifierReference(id) => {
            id.name.as_str().to_string()
        }
        oxc_ast::ast::JSXMemberExpressionObject::MemberExpression(m) => {
            format!("{}.{}", jsx_member_root(&m.object), m.property.name.as_str())
        }
        oxc_ast::ast::JSXMemberExpressionObject::ThisExpression(_) => "this".to_string(),
    }
}

fn expr_to_string_literal(expr: &Expression<'_>) -> Option<String> {
    match expr.get_inner_expression() {
        Expression::StringLiteral(lit) => lit.value.as_str().map(str::to_string),
        Expression::NumericLiteral(num) => Some(num.value.to_string()),
        Expression::TemplateLiteral(tpl) if tpl.expressions.is_empty() => tpl
            .quasis
            .first()
            .map(|q| q.value.raw.as_str().to_string()),
        _ => None,
    }
}

fn jsx_expr_to_string(expr: &JSXExpression<'_>) -> Option<String> {
    match expr {
        JSXExpression::StringLiteral(lit) => lit.value.as_str().map(str::to_string),
        JSXExpression::NumericLiteral(num) => Some(num.value.to_string()),
        JSXExpression::TemplateLiteral(tpl) if tpl.expressions.is_empty() => tpl
            .quasis
            .first()
            .map(|q| q.value.raw.as_str().to_string()),
        _ => expr.as_expression().and_then(expr_to_string_literal),
    }
}

fn extract_navigate_route_from_block(stmts: &[Statement<'_>]) -> Option<String> {
    for stmt in stmts {
        match stmt {
            Statement::ExpressionStatement(expr_stmt) => {
                if let Some(route) = extract_navigate_route_from_expr(&expr_stmt.expression) {
                    return Some(route);
                }
            }
            Statement::ReturnStatement(ret_stmt) => {
                if let Some(arg) = &ret_stmt.argument {
                    if let Some(route) = extract_navigate_route_from_expr(arg) {
                        return Some(route);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_navigate_route_from_arrow(arrow: &ArrowFunctionExpression<'_>) -> Option<String> {
    if let Some(body_expr) = arrow.get_expression() {
        if let Some(route) = extract_navigate_route_from_expr(body_expr) {
            return Some(route);
        }
    }
    match &arrow.body {
        ArrowFunctionBody::FunctionBody(block) => extract_navigate_route_from_block(&block.statements),
        _ => None,
    }
}

fn extract_navigate_route_from_expr(expr: &Expression<'_>) -> Option<String> {
    match expr.get_inner_expression() {
        Expression::ArrowFunctionExpression(arrow) => extract_navigate_route_from_arrow(arrow),
        Expression::CallExpression(call) => extract_navigate_route_from_call(call),
        Expression::SequenceExpression(seq) => seq
            .expressions
            .iter()
            .find_map(extract_navigate_route_from_expr),
        _ => None,
    }
}

fn extract_navigate_route_from_call(call: &CallExpression<'_>) -> Option<String> {
    let callee_str = match call.callee.get_inner_expression() {
        Expression::StaticMemberExpression(member) => {
            let obj = match member.object.get_inner_expression() {
                Expression::Identifier(id) => id.name.as_str(),
                _ => "",
            };
            format!("{obj}.{}", member.property.name.as_str())
        }
        Expression::Identifier(id) => id.name.as_str().to_string(),
        _ => String::new(),
    };

    if callee_str.ends_with(".navigate")
        || callee_str.ends_with(".push")
        || callee_str.ends_with(".replace")
        || callee_str == "navigate"
    {
        if let Some(Argument::StringLiteral(lit)) = call.arguments.first() {
            return lit.value.as_str().map(str::to_string);
        }
        if let Some(arg_expr) = call.arguments.first().and_then(|a| a.as_expression()) {
            return expr_to_string_literal(arg_expr);
        }
    }
    None
}

fn get_string_attr(el: &JSXElement<'_>, attr_name: &str) -> Option<String> {
    for item in &el.opening_element.attributes {
        if let JSXAttributeItem::Attribute(attr) = item {
            let name_match = match &attr.name {
                JSXAttributeName::Identifier(id) => id.name.as_str() == attr_name,
                _ => false,
            };
            if name_match {
                if let Some(val) = &attr.value {
                    match val {
                        JSXAttributeValue::StringLiteral(s) => {
                            return s.value.as_str().map(str::to_string);
                        }
                        JSXAttributeValue::ExpressionContainer(ec) => {
                            if let Some(s) = jsx_expr_to_string(&ec.expression) {
                                return Some(s);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    None
}

fn has_bool_or_truthy_attr(el: &JSXElement<'_>, attr_name: &str) -> bool {
    for item in &el.opening_element.attributes {
        if let JSXAttributeItem::Attribute(attr) = item {
            let name_match = match &attr.name {
                JSXAttributeName::Identifier(id) => id.name.as_str() == attr_name,
                _ => false,
            };
            if name_match {
                match &attr.value {
                    None => return true,
                    Some(JSXAttributeValue::ExpressionContainer(ec)) => {
                        if let Some(Expression::BooleanLiteral(b)) = ec.expression.as_expression() {
                            return b.value;
                        }
                        return true;
                    }
                    Some(JSXAttributeValue::StringLiteral(s)) => {
                        return !s
                            .value
                            .as_str()
                            .is_some_and(|v| v.eq_ignore_ascii_case("false"));
                    }
                    Some(JSXAttributeValue::Element(_)) | Some(JSXAttributeValue::Fragment(_)) => {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn normalize_dp_number(raw: &str) -> Option<String> {
    let cleaned = raw
        .trim()
        .trim_end_matches("px")
        .trim_end_matches("dp")
        .trim();
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.parse::<f64>().is_ok() {
        Some(cleaned.to_string())
    } else {
        None
    }
}

fn parse_css_color(raw: &str) -> Option<String> {
    let t = raw.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let clean = hex.trim();
        if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(format!("0xFF{}", clean.to_ascii_uppercase()));
        }
        if clean.len() == 8 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(format!("0x{}", clean.to_ascii_uppercase()));
        }
    }
    match t.to_ascii_lowercase().as_str() {
        "white" => Some("0xFFFFFFFF".to_string()),
        "black" => Some("0xFF000000".to_string()),
        "yellow" => Some("0xFFFFC400".to_string()),
        "red" => Some("0xFFFF5252".to_string()),
        _ => None,
    }
}

fn expr_to_kotlin_cond_or_str(expr: &Expression<'_>) -> Option<String> {
    match expr.get_inner_expression() {
        Expression::StringLiteral(s) => s.value.as_str().map(|v| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))),
        Expression::BooleanLiteral(b) => Some(if b.value { "true".to_string() } else { "false".to_string() }),
        Expression::Identifier(id) => Some(id.name.as_str().to_string()),
        Expression::ConditionalExpression(cond) => {
            let test = expr_to_kotlin_cond_or_str(&cond.test)?;
            let cons = expr_to_kotlin_cond_or_str(&cond.consequent)?;
            let alt = expr_to_kotlin_cond_or_str(&cond.alternate)?;
            Some(format!("if ({test}) {cons} else {alt}"))
        }
        Expression::UnaryExpression(u) => {
            let arg = expr_to_kotlin_cond_or_str(&u.argument)?;
            match u.operator {
                oxc_ast::ast::UnaryOperator::LogicalNot => Some(format!("!({arg})")),
                _ => None,
            }
        }
        _ => None,
    }
}

fn extract_inline_style_object(el: &JSXElement<'_>, style: &mut StyleProps) {
    use oxc_ast::ast::{ObjectPropertyKind, PropertyKey};
    for item in &el.opening_element.attributes {
        if let JSXAttributeItem::Attribute(attr) = item {
            let is_style = matches!(&attr.name, JSXAttributeName::Identifier(id) if id.name.as_str() == "style");
            if !is_style { continue; }
            if let Some(JSXAttributeValue::ExpressionContainer(ec)) = &attr.value {
                if let Some(Expression::ObjectExpression(obj)) = ec.expression.as_expression() {
                    for prop in &obj.properties {
                        if let ObjectPropertyKind::ObjectProperty(p) = prop {
                            let key = match &p.key {
                                PropertyKey::StaticIdentifier(id) => id.name.as_str().to_string(),
                                PropertyKey::StringLiteral(s) => s.value.as_str().unwrap_or("").to_string(),
                                _ => continue,
                            };
                            let val_str = expr_to_string_literal(&p.value);
                            match key.as_str() {
                                "backgroundColor" => {
                                    if let Some(v) = val_str.as_deref().and_then(parse_css_color) {
                                        style.bg_color = Some(v);
                                    }
                                }
                                "color" => {
                                    if let Some(v) = val_str.as_deref().and_then(parse_css_color) {
                                        style.text_color = Some(v);
                                    }
                                }
                                "borderColor" => {
                                    if let Some(v) = val_str.as_deref().and_then(parse_css_color) {
                                        style.border_color = Some(v);
                                    }
                                }
                                "borderRadius" => {
                                    if let Some(v) = val_str.as_deref().and_then(normalize_dp_number) {
                                        style.corner_radius_dp = Some(v);
                                    }
                                }
                                "maxWidth" => {
                                    if let Some(v) = val_str.as_deref().and_then(normalize_dp_number) {
                                        style.max_width_dp = Some(v);
                                    }
                                }
                                "padding" => {
                                    if style.padding_dp.is_none() {
                                        if let Some(v) = val_str.as_deref().and_then(normalize_dp_number) {
                                            style.padding_dp = Some(v);
                                        }
                                    }
                                }
                                "gap" => {
                                    if style.gap_dp.is_none() {
                                        if let Some(v) = val_str.as_deref().and_then(normalize_dp_number) {
                                            style.gap_dp = Some(v);
                                        }
                                    }
                                }
                                "fontSize" => {
                                    if let Some(v) = val_str.as_deref().and_then(normalize_dp_number) {
                                        style.font_size_sp = Some(v);
                                    }
                                }
                                "fontWeight" => {
                                    if let Some(v) = val_str {
                                        if v.eq_ignore_ascii_case("bold") || v == "600" || v == "700" || v == "800" {
                                            style.is_bold = true;
                                        }
                                    }
                                }
                                "textAlign" => {
                                    if let Some(v) = val_str {
                                        if v.eq_ignore_ascii_case("center") {
                                            style.center_align = true;
                                        }
                                    }
                                }
                                "width" => {
                                    if let Some(v) = val_str {
                                        if v.trim() == "100%" {
                                            style.fill_max_width = true;
                                        }
                                    }
                                }
                                "minHeight" => {
                                    if let Some(v) = val_str {
                                        if v.trim() == "100vh" || v.trim() == "100%" {
                                            style.fill_max_height = true;
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Translate the stable, static subset of Tailwind utilities into Compose style props.
/// Unsupported/dynamic utilities are intentionally left for diagnostics rather than guessed.
fn apply_tailwind_classes(el: &JSXElement<'_>, style: &mut StyleProps) {
    let Some(classes) = get_string_attr(el, "className").or_else(|| get_string_attr(el, "class")) else {
        return;
    };
    let spacing = |token: &str| -> Option<String> {
        let n = token.parse::<f32>().ok()?;
        Some(format!("{}", n * 4.0))
    };
    for class in classes.split_whitespace() {
        if let Some(v) = class.strip_prefix("p-").and_then(spacing) {
            style.padding_dp.get_or_insert(v);
        } else if let Some(v) = class.strip_prefix("gap-").and_then(spacing) {
            style.gap_dp.get_or_insert(v);
        } else if class == "w-full" {
            style.fill_max_width = true;
        } else if matches!(class, "h-screen" | "min-h-screen" | "h-full") {
            style.fill_max_height = true;
        } else if class == "font-bold" || class == "font-semibold" || class == "font-medium" {
            style.is_bold = true;
        } else if class == "text-center" {
            style.center_align = true;
        } else if let Some(v) = class.strip_prefix("rounded-") {
            let radius = match v {
                "none" => Some("0".to_string()), "sm" => Some("2".to_string()), "" => Some("4".to_string()),
                "md" => Some("6".to_string()), "lg" => Some("8".to_string()), "xl" => Some("12".to_string()),
                "2xl" => Some("16".to_string()), "3xl" => Some("24".to_string()), "full" => Some("999".to_string()),
                _ => v.parse::<f32>().ok().map(|n| format!("{}", n * 4.0)),
            };
            if let Some(r) = radius { style.corner_radius_dp.get_or_insert(r); }
        } else if let Some(size) = class.strip_prefix("text-") {
            let sp = match size {
                "xs" => Some("12"), "sm" => Some("14"), "base" => Some("16"),
                "lg" => Some("18"), "xl" => Some("20"), "2xl" => Some("24"),
                "3xl" => Some("30"), "4xl" => Some("36"), "5xl" => Some("48"),
                _ => None,
            };
            if let Some(v) = sp { style.font_size_sp.get_or_insert(v.to_string()); }
            else if let Some(c) = tailwind_color(size) { style.text_color.get_or_insert(c.to_string()); }
        } else if let Some(color) = class.strip_prefix("bg-").and_then(tailwind_color) {
            style.bg_color.get_or_insert(color.to_string());
        } else if let Some(v) = class.strip_prefix("max-w-") {
            let dp = match v { "xs" => Some("320"), "sm" => Some("384"), "md" => Some("448"),
                "lg" => Some("512"), "xl" => Some("576"), "2xl" => Some("672"),
                "3xl" => Some("768"), "4xl" => Some("896"), "5xl" => Some("1024"),
                "6xl" => Some("1152"), "7xl" => Some("1280"), "full" => None, _ => None };
            if let Some(v) = dp { style.max_width_dp.get_or_insert(v.to_string()); }
        }
    }
}

fn tailwind_color(token: &str) -> Option<&'static str> {
    let key = token.split('/').next().unwrap_or(token);
    let color = match key {
        "white" => "0xFFFFFFFF", "black" => "0xFF000000", "transparent" => "0x00000000",
        "slate-50" => "0xFFF8FAFC", "slate-100" => "0xFFF1F5F9", "slate-200" => "0xFFE2E8F0",
        "slate-500" => "0xFF64748B", "slate-700" => "0xFF334155", "slate-900" => "0xFF0F172A",
        "gray-50" => "0xFFF9FAFB", "gray-100" => "0xFFF3F4F6", "gray-200" => "0xFFE5E7EB",
        "gray-500" => "0xFF6B7280", "gray-700" => "0xFF374151", "gray-900" => "0xFF111827",
        "red-500" => "0xFFEF4444", "red-600" => "0xFFDC2626",
        "blue-500" => "0xFF3B82F6", "blue-600" => "0xFF2563EB",
        "green-500" => "0xFF22C55E", "green-600" => "0xFF16A34A",
        "yellow-400" => "0xFFFACC15", "yellow-500" => "0xFFEAB308",
        "purple-500" => "0xFFA855F7", "purple-600" => "0xFF9333EA",
        "pink-500" => "0xFFEC4899", "indigo-500" => "0xFF6366F1",
        _ => return None,
    };
    Some(color)
}

fn extract_style_props(el: &JSXElement<'_>) -> StyleProps {
    let padding_dp = get_string_attr(el, "padding")
        .or_else(|| get_string_attr(el, "p"))
        .and_then(|v| normalize_dp_number(&v));
    let gap_dp = get_string_attr(el, "gap")
        .or_else(|| get_string_attr(el, "spacing"))
        .and_then(|v| normalize_dp_number(&v));
    let fill_max_width =
        has_bool_or_truthy_attr(el, "fullWidth") || has_bool_or_truthy_attr(el, "fillWidth");
    let mut props = StyleProps {
        padding_dp,
        gap_dp,
        fill_max_width,
        ..StyleProps::default()
    };
    apply_tailwind_classes(el, &mut props);
    // Inline style wins over className, matching normal CSS precedence for this supported subset.
    extract_inline_style_object(el, &mut props);
    props
}

fn get_press_navigate_route(el: &JSXElement<'_>) -> Option<String> {
    for item in &el.opening_element.attributes {
        if let JSXAttributeItem::Attribute(attr) = item {
            let is_handler = match &attr.name {
                JSXAttributeName::Identifier(id) => {
                    matches!(id.name.as_str(), "onClick" | "onPress")
                }
                _ => false,
            };
            if is_handler {
                if let Some(JSXAttributeValue::ExpressionContainer(ec)) = &attr.value {
                    if let Some(expr) = ec.expression.as_expression() {
                        return extract_navigate_route_from_expr(expr);
                    }
                }
            }
        }
    }
    None
}

fn extract_text_from_children(children: &[JSXChild<'_>]) -> String {
    children
        .iter()
        .filter_map(|child| match child {
            JSXChild::Text(t) => Some(t.value.as_str().trim().to_string()),
            JSXChild::ExpressionContainer(ec) => jsx_expr_to_string(&ec.expression)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            _ => None,
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn deep_text(nodes: &[UiNode]) -> String {
    nodes
        .iter()
        .map(|node| match node {
            UiNode::Text { value, .. } => value.trim().to_string(),
            UiNode::Column { children, .. }
            | UiNode::Row { children, .. }
            | UiNode::Box { children, .. }
            | UiNode::Card { children, .. }
            | UiNode::Fragment(children)
            | UiNode::Custom { children, .. } => deep_text(children),
            _ => String::new(),
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn lower_jsx_child(child: &JSXChild<'_>) -> Vec<UiNode> {
    match child {
        JSXChild::Element(el) => vec![lower_jsx_element(el)],
        JSXChild::Fragment(frag) => {
            let children = frag.children.iter().flat_map(lower_jsx_child).collect();
            vec![UiNode::Fragment(children)]
        }
        JSXChild::ExpressionContainer(ec) => {
            if let Some(expr) = ec.expression.as_expression() {
                lower_expr_to_nodes(expr)
            } else {
                Vec::new()
            }
        }
        JSXChild::Text(t) => {
            let trimmed = t.value.as_str().trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![UiNode::Text {
                    value: trimmed.to_string(),
                    dynamic_expr: None,
                    style: StyleProps::default(),
                }]
            }
        }
        _ => Vec::new(),
    }
}

fn lower_expr_to_nodes(expr: &Expression<'_>) -> Vec<UiNode> {
    match expr.get_inner_expression() {
        Expression::Identifier(id) if id.name.as_str() == "children" => vec![UiNode::Custom {
            tag: SLOT.to_string(),
            text_fallback: String::new(),
            children: Vec::new(),
        }],
        Expression::JSXElement(el) => vec![lower_jsx_element(el)],
        Expression::JSXFragment(frag) => {
            let children = frag.children.iter().flat_map(lower_jsx_child).collect();
            vec![UiNode::Fragment(children)]
        }
        Expression::ParenthesizedExpression(paren) => lower_expr_to_nodes(&paren.expression),
        Expression::ConditionalExpression(cond) => {
            let mut out = Vec::new();
            out.extend(lower_expr_to_nodes(&cond.consequent));
            out.extend(lower_expr_to_nodes(&cond.alternate));
            out
        }
        Expression::LogicalExpression(logic) => lower_expr_to_nodes(&logic.right),
        _ => Vec::new(),
    }
}

fn lower_jsx_element(el: &JSXElement<'_>) -> UiNode {
    let tag = jsx_element_name(&el.opening_element.name);
    let mut style = extract_style_props(el);
    let children: Vec<UiNode> = el.children.iter().flat_map(lower_jsx_child).collect();

    match tag.as_str() {
        "Column" | "VStack" | "Stack" => UiNode::Column { style, children },
        "Row" | "HStack" => UiNode::Row { style, children },
        "Box" | "View" | "div" | "section" | "main" | "nav" | "header" | "footer" | "article"
        | "aside" => UiNode::Box { style, children },
        "ScrollColumn" | "ScrollView" => UiNode::ScrollColumn { style, children },
        "Card" | "Surface" => UiNode::Card { style, children },
        "Spacer" | "br" => {
            let size_dp = get_string_attr(el, "size")
                .or_else(|| get_string_attr(el, "height"))
                .and_then(|v| normalize_dp_number(&v))
                .unwrap_or_else(|| "12".to_string());
            UiNode::Spacer { size_dp }
        }
        "Text" | "p" | "span" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "label" => {
            let attr_text = get_string_attr(el, "text").or_else(|| get_string_attr(el, "value"));
            let value = attr_text.unwrap_or_else(|| extract_text_from_children(&el.children));
            let dynamic_expr = el.children.iter().find_map(|c| {
                if let JSXChild::ExpressionContainer(ec) = c {
                    ec.expression.as_expression().and_then(|e| {
                        expr_to_kotlin_value(e).or_else(|| expr_to_kotlin_cond_or_str(e))
                    })
                } else {
                    None
                }
            });
            if style.font_size_sp.is_none() {
                match tag.as_str() {
                    "h1" => style.font_size_sp = Some("28".to_string()),
                    "h2" => style.font_size_sp = Some("22".to_string()),
                    "h3" => style.font_size_sp = Some("18".to_string()),
                    "label" => {
                        style.font_size_sp = style.font_size_sp.or(Some("13".to_string()));
                        style.is_bold = true;
                    }
                    _ => {}
                }
            }
            UiNode::Text { value, dynamic_expr, style }
        }
        "TextField" | "Input" | "input" | "textarea" => {
            let placeholder = get_string_attr(el, "placeholder")
                .or_else(|| get_string_attr(el, "label"))
                .unwrap_or_else(|| "Enter text".to_string());
            let field_kind = get_string_attr(el, "type").unwrap_or_else(|| "text".to_string());
            UiNode::TextField { placeholder, field_kind, style }
        }
        "Button" | "button" | "Link" => {
            let label = get_string_attr(el, "title")
                .or_else(|| get_string_attr(el, "label"))
                .unwrap_or_else(|| deep_text(&children));
            let dynamic_label = el.children.iter().find_map(|c| {
                if let JSXChild::ExpressionContainer(ec) = c {
                    ec.expression.as_expression().and_then(expr_to_kotlin_cond_or_str)
                } else {
                    None
                }
            });
            let navigate_to = get_press_navigate_route(el)
                .or_else(|| get_string_attr(el, "href"))
                .map(|r| r.trim_start_matches('/').to_string());
            let is_submit = get_string_attr(el, "type").as_deref() == Some("submit");
            UiNode::Button {
                label,
                dynamic_label,
                navigate_to,
                uses_firebase_auth: is_submit,
                on_click: get_on_click_handler(el),
                style,
            }
        }
        "Image" | "img" => {
            let src = get_string_attr(el, "src")
                .or_else(|| get_string_attr(el, "source"))
                .unwrap_or_default();
            let alt = get_string_attr(el, "alt").unwrap_or_else(|| "Image".to_string());
            UiNode::Image { src, alt, style }
        }
        "BottomNav" => {
            let items = el
                .children
                .iter()
                .filter_map(|c| match c {
                    JSXChild::Element(item_el) => {
                        let item_tag = jsx_element_name(&item_el.opening_element.name);
                        if item_tag == "NavItem" || item_tag == "Tab" {
                            let label = get_string_attr(item_el, "label")
                                .unwrap_or_else(|| extract_text_from_children(&item_el.children));
                            let route = get_string_attr(item_el, "to")
                                .or_else(|| get_string_attr(item_el, "route"))
                                .unwrap_or_else(|| to_route_key(&label));
                            Some(NavTab { label, route })
                        } else {
                            None
                        }
                    }
                    _ => None,
                })
                .collect();
            UiNode::BottomNav { items }
        }
        _ => {
            let text_fallback = extract_text_from_children(&el.children);
            UiNode::Custom {
                tag,
                text_fallback,
                children,
            }
        }
    }
}

fn extract_ui_from_block(stmts: &[Statement<'_>]) -> Option<UiNode> {
    for stmt in stmts {
        if let Statement::ReturnStatement(ret_stmt) = stmt {
            if let Some(arg) = &ret_stmt.argument {
                let mut nodes = lower_expr_to_nodes(arg);
                if nodes.len() == 1 {
                    return nodes.pop();
                } else if !nodes.is_empty() {
                    return Some(UiNode::Fragment(nodes));
                }
            }
        }
    }
    None
}

fn extract_ui_from_arrow(arrow: &ArrowFunctionExpression<'_>) -> Option<UiNode> {
    if let Some(expr) = arrow.get_expression() {
        let mut nodes = lower_expr_to_nodes(expr);
        if nodes.len() == 1 {
            return nodes.pop();
        } else if !nodes.is_empty() {
            return Some(UiNode::Fragment(nodes));
        }
    }
    match &arrow.body {
        ArrowFunctionBody::FunctionBody(block) => extract_ui_from_block(&block.statements),
        _ => None,
    }
}

fn find_components_in_program(
    program: &oxc_ast::ast::Program<'_>,
    fallback_stem: &str,
) -> Vec<(String, UiNode)> {
    let mut found = Vec::new();
    let default_comp_name = to_pascal_identifier(fallback_stem);

    for stmt in &program.body {
        match stmt {
            Statement::ExportDefaultDeclaration(export_decl) => match &export_decl.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(func) => {
                    let name = func
                        .id
                        .as_ref()
                        .map(|id| to_pascal_identifier(id.name.as_str()))
                        .unwrap_or_else(|| default_comp_name.clone());
                    if let Some(body) = &func.body {
                        if let Some(node) = extract_ui_from_block(&body.statements) {
                            found.push((name, node));
                        }
                    }
                }
                ExportDefaultDeclarationKind::ArrowFunctionExpression(arrow) => {
                    if let Some(node) = extract_ui_from_arrow(arrow) {
                        found.push((default_comp_name.clone(), node));
                    }
                }
                _ => {
                    if let Some(expr) = export_decl.declaration.as_expression() {
                        let mut nodes = lower_expr_to_nodes(expr);
                        if let Some(node) = nodes.pop() {
                            found.push((default_comp_name.clone(), node));
                        }
                    }
                }
            },
            Statement::FunctionDeclaration(func) => {
                if let Some(id) = &func.id {
                    let name = to_pascal_identifier(id.name.as_str());
                    if name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                        if let Some(body) = &func.body {
                            if let Some(node) = extract_ui_from_block(&body.statements) {
                                found.push((name, node));
                            }
                        }
                    }
                }
            }
            Statement::VariableDeclaration(var_decl) => {
                if matches!(
                    var_decl.kind,
                    VariableDeclarationKind::Const | VariableDeclarationKind::Let
                ) {
                    for decl in &var_decl.declarations {
                        if let Some(ident_name) = decl.id.get_identifier_name() {
                            let name = to_pascal_identifier(ident_name.as_str());
                            if name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                                if let Some(init) = &decl.init {
                                    if let Expression::ArrowFunctionExpression(arrow) =
                                        init.get_inner_expression()
                                    {
                                        if let Some(node) = extract_ui_from_arrow(arrow) {
                                            found.push((name, node));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    found
}

pub fn collect_referenced_assets(node: &UiNode, out: &mut Vec<String>) {
    match node {
        UiNode::Column { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Box { children, .. }
        | UiNode::ScrollColumn { children, .. }
        | UiNode::Card { children, .. }
        | UiNode::Fragment(children)
        | UiNode::Custom { children, .. } => {
            for child in children {
                collect_referenced_assets(child, out);
            }
        }
        UiNode::Image { src, .. } => {
            if !src.is_empty() {
                out.push(src.clone());
            }
        }
        UiNode::Text { .. }
        | UiNode::TextField { .. }
        | UiNode::Button { .. }
        | UiNode::Spacer { .. }
        | UiNode::BottomNav { .. } => {}
    }
}

fn collect_unmapped_tags(node: &UiNode, tags: &mut HashSet<String>) {
    match node {
        UiNode::Custom { tag, children, .. } => {
            tags.insert(tag.clone());
            for child in children {
                collect_unmapped_tags(child, tags);
            }
        }
        UiNode::Column { children, .. }
        | UiNode::Row { children, .. }
        | UiNode::Box { children, .. }
        | UiNode::ScrollColumn { children, .. }
        | UiNode::Card { children, .. }
        | UiNode::Fragment(children) => {
            for child in children {
                collect_unmapped_tags(child, tags);
            }
        }
        UiNode::Text { .. }
        | UiNode::TextField { .. }
        | UiNode::Button { .. }
        | UiNode::Image { .. }
        | UiNode::Spacer { .. }
        | UiNode::BottomNav { .. } => {}
    }
}

fn collect_classes_from_stmt(stmt: &Statement<'_>, classes: &mut HashSet<String>) {
    match stmt {
        Statement::ExpressionStatement(expr_stmt) => {
            collect_classes_from_expr(&expr_stmt.expression, classes);
        }
        Statement::ReturnStatement(ret_stmt) => {
            if let Some(arg) = &ret_stmt.argument {
                collect_classes_from_expr(arg, classes);
            }
        }
        Statement::IfStatement(if_stmt) => {
            collect_classes_from_stmt(&if_stmt.consequent, classes);
            if let Some(alt) = &if_stmt.alternate {
                collect_classes_from_stmt(alt, classes);
            }
        }
        Statement::BlockStatement(block) => {
            for s in &block.body {
                collect_classes_from_stmt(s, classes);
            }
        }
        Statement::FunctionDeclaration(func) => {
            if let Some(body) = &func.body {
                for s in &body.statements {
                    collect_classes_from_stmt(s, classes);
                }
            }
        }
        Statement::VariableDeclaration(var_decl) => {
            for decl in &var_decl.declarations {
                if let Some(init) = &decl.init {
                    collect_classes_from_expr(init, classes);
                }
            }
        }
        Statement::ExportDefaultDeclaration(export_decl) => match &export_decl.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(func) => {
                if let Some(body) = &func.body {
                    for s in &body.statements {
                        collect_classes_from_stmt(s, classes);
                    }
                }
            }
            ExportDefaultDeclarationKind::ArrowFunctionExpression(arrow) => {
                collect_classes_from_arrow(arrow, classes);
            }
            _ => {
                if let Some(expr) = export_decl.declaration.as_expression() {
                    collect_classes_from_expr(expr, classes);
                }
            }
        },
        _ => {}
    }
}

fn collect_classes_from_arrow(arrow: &ArrowFunctionExpression<'_>, classes: &mut HashSet<String>) {
    if let Some(expr) = arrow.get_expression() {
        collect_classes_from_expr(expr, classes);
    }
    if let ArrowFunctionBody::FunctionBody(block) = &arrow.body {
        for s in &block.statements {
            collect_classes_from_stmt(s, classes);
        }
    }
}

fn collect_classes_from_expr(expr: &Expression<'_>, classes: &mut HashSet<String>) {
    match expr.get_inner_expression() {
        Expression::JSXElement(el) => collect_classes_from_jsx(el, classes),
        Expression::JSXFragment(frag) => {
            for child in &frag.children {
                collect_classes_from_jsx_child(child, classes);
            }
        }
        Expression::ParenthesizedExpression(paren) => {
            collect_classes_from_expr(&paren.expression, classes);
        }
        Expression::ConditionalExpression(cond) => {
            collect_classes_from_expr(&cond.consequent, classes);
            collect_classes_from_expr(&cond.alternate, classes);
        }
        Expression::LogicalExpression(logic) => {
            collect_classes_from_expr(&logic.left, classes);
            collect_classes_from_expr(&logic.right, classes);
        }
        Expression::ArrowFunctionExpression(arrow) => {
            collect_classes_from_arrow(arrow, classes);
        }
        _ => {}
    }
}

fn collect_classes_from_jsx_child(child: &JSXChild<'_>, classes: &mut HashSet<String>) {
    match child {
        JSXChild::Element(el) => collect_classes_from_jsx(el, classes),
        JSXChild::Fragment(frag) => {
            for c in &frag.children {
                collect_classes_from_jsx_child(c, classes);
            }
        }
        JSXChild::ExpressionContainer(ec) => {
            if let Some(expr) = ec.expression.as_expression() {
                collect_classes_from_expr(expr, classes);
            }
        }
        _ => {}
    }
}

fn collect_classes_from_jsx(el: &JSXElement<'_>, classes: &mut HashSet<String>) {
    if let Some(cls_str) =
        get_string_attr(el, "className").or_else(|| get_string_attr(el, "class"))
    {
        for tok in cls_str.split_whitespace() {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                classes.insert(trimmed.to_string());
            }
        }
    }
    for child in &el.children {
        collect_classes_from_jsx_child(child, classes);
    }
}

fn should_skip_dir(dir_name: &str) -> bool {
    matches!(
        dir_name,
        "node_modules" | ".next" | ".git" | "out" | "dist" | "build" | ".turbo" | ".cache"
    )
}

pub fn collect_tsx_files(input: &Path) -> Vec<PathBuf> {
    if input.is_file() {
        return vec![input.to_path_buf()];
    }
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(input) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if !should_skip_dir(name) {
                    files.extend(collect_tsx_files(&p));
                }
            } else if p.extension().and_then(|e| e.to_str()) == Some("tsx") {
                files.push(p);
            }
        }
    }
    files.sort();
    files
}

fn file_stem(path: &Path) -> &str {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("")
}

/// app/vote/[id]/page.tsx -> "vote/{id}". Folders like (group) are not part of the URL.
fn page_route(root: &Path, file: &Path) -> String {
    let dir = file.parent().unwrap_or(root);
    let parts: Vec<String> = dir
        .strip_prefix(root)
        .unwrap_or(dir)
        .iter()
        .filter_map(|p| p.to_str())
        .filter(|p| !p.starts_with('(') && *p != "app" && *p != "src")
        .map(|p| {
            if p.starts_with('[') {
                format!("{{{}}}", p.trim_matches(|c| c == '[' || c == ']' || c == '.'))
            } else {
                p.to_string()
            }
        })
        .collect();
    if parts.is_empty() {
        "home".to_string()
    } else {
        parts.join("/")
    }
}

/// The name of the `export default` component in a file.
fn default_export_name(program: &oxc_ast::ast::Program<'_>, stem: &str) -> Option<String> {
    program.body.iter().find_map(|stmt| {
        let Statement::ExportDefaultDeclaration(export) = stmt else {
            return None;
        };
        Some(match &export.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(func) => func
                .id
                .as_ref()
                .map(|id| to_pascal_identifier(id.name.as_str()))
                .unwrap_or_else(|| to_pascal_identifier(stem)),
            other => match other.as_expression().map(|e| e.get_inner_expression()) {
                Some(Expression::Identifier(id)) => to_pascal_identifier(id.name.as_str()),
                _ => to_pascal_identifier(stem),
            },
        })
    })
}


/// Extracts simple `const [value, setValue] = useState(initial)` declarations.
/// This deliberately accepts only literal initial values; complex initializers
/// are diagnosed by leaving them out instead of emitting invalid Kotlin.
fn extract_use_state_vars(source: &str) -> Vec<StateVar> {
    let mut vars = Vec::new();
    let mut cursor = 0usize;
    while let Some(found) = source[cursor..].find("useState(") {
        let call_start = cursor + found;
        let prefix = &source[..call_start];
        let Some(open) = prefix.rfind('[') else { cursor = call_start + 9; continue; };
        let Some(close) = prefix[open..].find(']') else { cursor = call_start + 9; continue; };
        let binding = &prefix[open + 1..open + close];
        let Some((state_name, _setter)) = binding.split_once(',') else { cursor = call_start + 9; continue; };
        let state_name = state_name.trim();
        if !is_valid_kotlin_identifier(state_name) { cursor = call_start + 9; continue; }

        let value_start = call_start + "useState(".len();
        let mut depth = 1i32;
        let mut end = value_start;
        for (offset, ch) in source[value_start..].char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' => { depth -= 1; if depth == 0 { end = value_start + offset; break; } },
                ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        if end <= value_start { cursor = value_start; continue; }
        let raw = source[value_start..end].trim();
        let initial_kotlin = if raw == "true" || raw == "false" {
            raw.to_string()
        } else if raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2 {
            format!("\"{}\"", crate::codegen_compose::escape_kotlin_string(&raw[1..raw.len()-1]))
        } else if raw.parse::<i64>().is_ok() {
            raw.to_string()
        } else if raw.parse::<f64>().is_ok() {
            format!("{raw}f")
        } else {
            cursor = end + 1;
            continue;
        };
        let name = match state_name {
            "isLogin" => "isLoginState".to_string(),
            "loading" => "loadingState".to_string(),
            other => other.to_string(),
        };
        if !vars.iter().any(|v: &StateVar| v.name == name) {
            vars.push(StateVar { name, initial_kotlin });
        }
        cursor = end + 1;
    }
    vars
}

fn is_valid_kotlin_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

pub fn parse_screens_from_input(input_path: &Path) -> (Vec<ScreenDef>, Vec<String>, LearnedRules) {
    let tsx_files = collect_tsx_files(input_path);
    if tsx_files.is_empty() {
        eprintln!("No .tsx files found in {}", input_path.display());
        std::process::exit(1);
    }

    let mut screens: Vec<ScreenDef> = Vec::new();
    let mut seen_components: HashSet<String> = HashSet::new();
    let mut referenced_assets: Vec<String> = Vec::new();
    let mut learned_tags: HashSet<String> = HashSet::new();
    let mut learned_classes: HashSet<String> = HashSet::new();

    // Without any page.tsx (not a Next.js app) every component is a page, as before.
    let is_next = tsx_files.iter().any(|f| file_stem(f) == "page");

    for file_path in &tsx_files {
        let source_text = fs::read_to_string(file_path)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", file_path.display()));
        let allocator = Allocator::default();
        let source_type = SourceType::tsx();
        let ret = Parser::new(&allocator, &source_text, source_type).parse();

        if ret.fatal_error {
            eprintln!(
                "[WARN] Parser fatal error on {}; skipping file.",
                file_path.display()
            );
            continue;
        }
        if !ret.diagnostics.is_empty() {
            println!(
                "[INFO] Ignoring {} parser hint(s) in {} and extracting UI.",
                ret.diagnostics.len(),
                file_path.display()
            );
        }

        for stmt in &ret.program.body {
            collect_classes_from_stmt(stmt, &mut learned_classes);
        }

        let fallback_stem = file_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Screen");

        let mut components = find_components_in_program(&ret.program, fallback_stem);
        if components.is_empty() {
            println!(
                "[INFO] No renderable UI component in {}; skipped.",
                file_path.display()
            );
            continue;
        }

        let default_name = default_export_name(&ret.program, fallback_stem);

        for (mut comp_name, root_ui) in components.drain(..) {
            let is_default = default_name.as_deref() == Some(comp_name.as_str());
            let kind = match fallback_stem {
                _ if !is_next => ScreenKind::Page,
                "page" if is_default => ScreenKind::Page,
                "layout" if is_default => ScreenKind::Layout,
                _ => ScreenKind::Component,
            };
            if seen_components.contains(&comp_name) {
                comp_name = to_pascal_identifier(&format!("{fallback_stem}_{comp_name}"));
            }
            seen_components.insert(comp_name.clone());

            collect_referenced_assets(&root_ui, &mut referenced_assets);
            collect_unmapped_tags(&root_ui, &mut learned_tags);
            let route = if is_next && kind == ScreenKind::Page {
                page_route(input_path, file_path)
            } else {
                to_route_key(&comp_name)
            };
            let title = comp_name.trim_end_matches("Screen").to_string();
            screens.push(ScreenDef {
                kind,
                component_name: comp_name,
                route,
                title: if title.is_empty() {
                    "Screen".to_string()
                } else {
                    title
                },
                root: root_ui,
                state_vars: extract_use_state_vars(&source_text),
            });
        }
    }

    if screens.is_empty() {
        eprintln!("No UI screens generated from {}", input_path.display());
        std::process::exit(1);
    }

    let learned_rules = LearnedRules {
        tags: learned_tags.into_iter().collect(),
        classes: learned_classes.into_iter().collect(),
    };

    (screens, referenced_assets, learned_rules)
}
fn rewrite_state_ident(raw: &str) -> String {
    match raw {
        "isLogin" => "isLoginState".to_string(),
        "loading" => "loadingState".to_string(),
        other => other.to_string(),
    }
}

fn expr_to_kotlin_value(expr: &Expression<'_>) -> Option<String> {
    match expr {
        Expression::ParenthesizedExpression(paren) => expr_to_kotlin_value(&paren.expression),
        Expression::BooleanLiteral(b) => Some(if b.value { "true" } else { "false" }.to_string()),
        Expression::StringLiteral(s) => {
            Some(format!("\"{}\"", crate::codegen_compose::escape_kotlin_string(s.value.as_str()?)))
        }
        Expression::Identifier(id) => Some(rewrite_state_ident(id.name.as_str())),
        Expression::UnaryExpression(u) => {
            let inner = expr_to_kotlin_value(&u.argument)?;
            match u.operator {
                oxc_ast::ast::UnaryOperator::LogicalNot => Some(format!("!{inner}")),
                oxc_ast::ast::UnaryOperator::UnaryNegation => Some(format!("-{inner}")),
                _ => None,
            }
        }
        Expression::BinaryExpression(bin) => {
            let left = expr_to_kotlin_value(&bin.left)?;
            let right = expr_to_kotlin_value(&bin.right)?;
            let op = format!("{:?}", bin.operator);
            let symbol = match op.as_str() {
                "Addition" => "+",
                "Subtraction" => "-",
                "Multiplication" => "*",
                "Division" => "/",
                "Remainder" => "%",
                "Equality" | "StrictEquality" => "==",
                "Inequality" | "StrictInequality" => "!=",
                "LessThan" => "<",
                "LessEqualThan" => "<=",
                "GreaterThan" => ">",
                "GreaterEqualThan" => ">=",
                "LogicalAnd" => "&&",
                "LogicalOr" => "||",
                _ => return None,
            };
            Some(format!("({left} {symbol} {right})"))
        }
        _ => None,
    }
}

fn expr_to_kotlin_handler(expr: &Expression<'_>) -> Option<String> {
    match expr {
        Expression::ArrowFunctionExpression(arrow) => {
            if let Some(body_expr) = arrow.body.as_expression() {
                return expr_to_kotlin_handler(body_expr);
            }
            None
        }
        Expression::ParenthesizedExpression(paren) => expr_to_kotlin_handler(&paren.expression),
        Expression::CallExpression(call) => {
            if let Some(ident) = call.callee.get_identifier_reference() {
                let name = ident.name.as_str();
                if let Some(setter_target) = name.strip_prefix("set") {
                    if let Some(first_ch) = setter_target.chars().next() {
                        let state_base = format!(
                            "{}{}",
                            first_ch.to_ascii_lowercase(),
                            &setter_target[first_ch.len_utf8()..]
                        );
                        let kt_var = rewrite_state_ident(&state_base);
                        if let Some(arg_expr) = call.arguments.first().and_then(|a| a.as_expression()) {
                            let val_str = expr_to_kotlin_value(arg_expr)?;
                            return Some(format!("{kt_var} = {val_str}"));
                        }
                    }
                }
            }
            extract_navigate_route_from_expr(expr)
                .map(|route| format!("onNavigate(\"{}\")", crate::codegen_compose::escape_kotlin_string(&route)))
        }
        _ => extract_navigate_route_from_expr(expr)
            .map(|route| format!("onNavigate(\"{}\")", crate::codegen_compose::escape_kotlin_string(&route))),
    }
}

fn get_on_click_handler(el: &JSXElement<'_>) -> Option<String> {
    for item in &el.opening_element.attributes {
        if let JSXAttributeItem::Attribute(attr) = item {
            let is_handler = match &attr.name {
                JSXAttributeName::Identifier(id) => {
                    matches!(id.name.as_str(), "onClick" | "onPress")
                }
                _ => false,
            };
            if is_handler {
                if let Some(JSXAttributeValue::ExpressionContainer(ec)) = &attr.value {
                    if let Some(expr) = ec.expression.as_expression() {
                        if let Some(handler) = expr_to_kotlin_handler(expr) {
                            return Some(handler);
                        }
                    }
                }
            }
        }
    }
    None
}



#[cfg(test)]
mod state_extraction_tests {
    use super::extract_use_state_vars;

    #[test]
    fn extracts_literal_react_state() {
        let vars = extract_use_state_vars(
            r#"
            const [count, setCount] = useState(0);
            const [isOpen, setIsOpen] = useState(false);
            const [message, setMessage] = useState("Hello");
            "#,
        );
        assert_eq!(vars.len(), 3);
        assert!(vars.iter().any(|v| v.name == "count" && v.initial_kotlin == "0"));
        assert!(vars.iter().any(|v| v.name == "isOpen" && v.initial_kotlin == "false"));
        assert!(vars.iter().any(|v| v.name == "message" && v.initial_kotlin == r#""Hello""#));
    }

    #[test]
    fn skips_non_literal_initializers() {
        let vars = extract_use_state_vars(
            "const [items, setItems] = useState([]); const [count, setCount] = useState(1);",
        );
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0].name, "count");
    }
}
