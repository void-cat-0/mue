//! Markup read at runtime: the [`view!`](crate::view) grammar over
//! registered components, so a page can change without a rebuild (or be
//! edited live).
//!
//! A source only arranges registered pieces. Elements name components,
//! attributes take literal values, `{name}` reads a value the application
//! exposes, an `on_*` attribute names a registered action, and `if` and
//! `for` read exposed flags and lists. Logic stays in Rust.
//!
//! ```
//! use mue_components::markup::Markup;
//! use mue_core::prelude::*;
//!
//! let count = signal(0);
//! let mut ui = Markup::new();
//! ui.display("count", count);
//! ui.action("add", move || count.update(|n| *n += 1));
//! let page = ui.build(r#"
//!     vstack(gap = 8, style = { padding: 16px; align-items: center; }) {
//!         "Clicked {count} times"
//!         button("Add", primary = true, on_activate = "add")
//!     }
//! "#);
//! assert!(page.is_ok());
//! let error = ui.build("vstack { buton(\"Add\") }").err().unwrap();
//! assert_eq!((error.line, error.column), (1, 10));
//! ```
//!
//! | Markup | Means |
//! | --- | --- |
//! | `name(args) { children }` | A registered component; arguments and braces are optional. |
//! | `"Text {value}"` | A text node; `{name}` follows an exposed text value. |
//! | `{name}` | An exposed text value as a text node. |
//! | `gap = 8`, `primary = true` | A literal argument. |
//! | `checked = {flag}` | An exposed value as an argument. |
//! | `on_activate = "save"` | A registered action. |
//! | `style = { padding: 12px; }` | Style declarations (common properties). |
//! | `if flag { .. } else { .. }`, `if !flag { .. }` | Shown while an exposed flag holds. |
//! | `for item in list { "{item.title}" }` | One copy per record of an exposed list. |
//!
//! Built-in components: `stack`, `vstack`, `hstack`, `wrap`, `center`, `box`,
//! `text`, `heading(level = 1..6)`, `button(primary, variant, on_activate)`,
//! `badge`, `switch(checked)`, `checkbox(checked)`, `progress(value, max)`
//! (0 to 100 by default), and `spinner`; every one takes `style`, `gap`,
//! `width`, `height`, `padding`, `grow`, `color`, and `background`. Register
//! more with [`Markup::component`].

use crate::prelude::*;
use mue_core::prelude::*;
use mue_core::{Size, units::FontSize};
use mue_macroquad::{
    node::{ChildrenPlan, join_children},
    paint::{color::Color, shader::Brush},
};
use std::{cell::RefCell, collections::HashMap, fmt, rc::Rc};

/// One record of an exposed list: named text fields, read in a `for` body
/// as `{item.field}`. An item is kept while its record is unchanged.
pub type Record = Rc<[(Rc<str>, Rc<str>)]>;

/// Builds a component from its arguments and children.
pub type ComponentFn = Rc<dyn Fn(&mut Args, Vec<ChildrenPlan>) -> Result<Node, String>>;

/// A value the application exposes to markup.
#[derive(Clone)]
enum Value {
    Text(Prop<Rc<str>>),
    Flag(Prop<bool>),
    Toggle(Signal<bool>),
    Number(Prop<f32>),
    List(Prop<Rc<[Record]>>),
}

/// Where markup went wrong: 1-based line and column, and what.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkupError {
    /// The 1-based line.
    pub line: usize,
    /// The 1-based column.
    pub column: usize,
    /// What went wrong.
    pub message: String,
}

impl fmt::Display for MarkupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for MarkupError {}

type Pos = (usize, usize);

fn error(pos: Pos, message: impl Into<String>) -> MarkupError {
    MarkupError { line: pos.0, column: pos.1, message: message.into() }
}

/// The registry markup is built against: components, values, and actions.
/// Cheap to clone; clones share the registry.
#[derive(Clone)]
pub struct Markup(Rc<RefCell<Registry>>);

struct Registry {
    components: HashMap<Rc<str>, ComponentFn>,
    values: HashMap<Rc<str>, Value>,
    actions: HashMap<Rc<str>, Rc<dyn Fn()>>,
}

impl Default for Markup {
    fn default() -> Self {
        Self::new()
    }
}

impl Markup {
    /// A registry with the built-in components.
    pub fn new() -> Self {
        let markup = Self(Rc::new(RefCell::new(Registry {
            components: HashMap::new(),
            values: HashMap::new(),
            actions: HashMap::new(),
        })));
        builtins(&markup);
        markup
    }

    /// Register a component under `name` (replacing one of that name).
    pub fn component(
        &mut self,
        name: &str,
        build: impl Fn(&mut Args, Vec<ChildrenPlan>) -> Result<Node, String> + 'static,
    ) -> &mut Self {
        self.0.borrow_mut().components.insert(name.into(), Rc::new(build));
        self
    }

    fn value(&mut self, name: &str, value: Value) -> &mut Self {
        self.0.borrow_mut().values.insert(name.into(), value);
        self
    }

    /// Expose a text value: `{name}` and `"..{name}.."` follow it.
    pub fn text(&mut self, name: &str, value: impl Into<Prop<Rc<str>>>) -> &mut Self {
        self.value(name, Value::Text(value.into()))
    }

    /// Expose any displayed value (a number, say) as text.
    pub fn display<T: fmt::Display + Clone + 'static>(&mut self, name: &str, value: impl Into<Prop<T>>) -> &mut Self {
        let text: Prop<Rc<str>> = match value.into() {
            Prop::Static(value) => Prop::Static(Rc::from(value.to_string())),
            Prop::Dynamic(value) => computed(move |_| Rc::<str>::from(value.get_clone().to_string())).into(),
        };
        self.text(name, text)
    }

    /// Expose a flag for `if name` and boolean arguments.
    pub fn flag(&mut self, name: &str, value: impl Into<Prop<bool>>) -> &mut Self {
        self.value(name, Value::Flag(value.into()))
    }

    /// Expose a flag the markup may change (`switch(checked = {name})`).
    pub fn toggle(&mut self, name: &str, value: Signal<bool>) -> &mut Self {
        self.value(name, Value::Toggle(value))
    }

    /// Expose a number for numeric arguments (`progress(value = {name})`).
    pub fn number(&mut self, name: &str, value: impl Into<Prop<f32>>) -> &mut Self {
        self.value(name, Value::Number(value.into()))
    }

    /// Expose a list for `for item in name`.
    pub fn list(&mut self, name: &str, value: impl Into<Prop<Rc<[Record]>>>) -> &mut Self {
        self.value(name, Value::List(value.into()))
    }

    /// Register an action for `on_* = "name"`.
    pub fn action(&mut self, name: &str, action: impl Fn() + 'static) -> &mut Self {
        self.0.borrow_mut().actions.insert(name.into(), Rc::new(action));
        self
    }

    /// Parse `source` into a document that can be built many times.
    pub fn parse(&self, source: &str) -> Result<Document, MarkupError> {
        let tokens = tokenize(source)?;
        let mut parser = Parser { tokens, at: 0 };
        let nodes = parser.nodes(None)?;
        Ok(Document(Rc::from(nodes)))
    }

    /// Parse and build `source`: one root node, or a transparent container
    /// around several. Names are resolved now, so an unknown component,
    /// value, attribute, or action is an error here.
    pub fn build(&self, source: &str) -> Result<Node, MarkupError> {
        self.instantiate(&self.parse(source)?)
    }

    /// Build a parsed document.
    pub fn instantiate(&self, document: &Document) -> Result<Node, MarkupError> {
        let scope = Scope::default();
        let mut plans = Vec::new();
        for node in document.0.iter() {
            plans.push(self.node(node, &scope)?);
        }
        if plans.len() == 1 && let Some(Built::Node(_)) = plans.first() {
            let Some(Built::Node(node)) = plans.pop() else { unreachable!() };
            return Ok(node);
        }
        Ok(flexbox()
            .style(style! { flex-direction: column; })
            .children(plans.into_iter().map(Built::plan).collect::<Vec<_>>())
            .into_node())
    }

    fn node(&self, node: &Ast, scope: &Scope) -> Result<Built, MarkupError> {
        match node {
            Ast::Text(text, pos) => Ok(Built::Node(mue_macroquad::node::text(self.interpolate(text, *pos, scope)?).into_node())),
            Ast::Ref(name, pos) => match self.resolve(name, *pos, scope)? {
                Resolved::Text(text) => Ok(Built::Node(mue_macroquad::node::text(text).into_node())),
                _ => Err(error(*pos, format!("`{name}` is not text"))),
            },
            Ast::Element { name, pos, positional, named, style, children } => {
                let component = self
                    .0
                    .borrow()
                    .components
                    .get(name.as_ref())
                    .cloned()
                    .ok_or_else(|| error(*pos, format!("unknown component `{name}`")))?;
                let mut kids = Vec::new();
                for child in children.iter() {
                    kids.push(self.node(child, scope)?.plan());
                }
                let mut args = Args {
                    markup: self.clone(),
                    scope: scope.clone(),
                    pos: *pos,
                    component: name.clone(),
                    positional: positional.clone(),
                    named: named.clone(),
                    used: Vec::new(),
                    style: match style {
                        Some(style) => parse_style(style).map_err(|(offset, message)| {
                            error((style.pos.0, style.pos.1 + offset), message)
                        })?,
                        None => Style::new(),
                    },
                    failure: None,
                };
                let built = component(&mut args, kids).map_err(|message| error(*pos, message))?;
                if let Some(failure) = args.failure.take() {
                    return Err(failure);
                }
                if let Some((attribute, at)) = args.named.iter().find(|(key, _)| !args.used.contains(key)).map(|(key, arg)| (key.clone(), arg.pos())) {
                    return Err(error(at, format!("`{name}` has no attribute `{attribute}`")));
                }
                Ok(Built::Node(built))
            }
            Ast::If { negate, condition, pos, then, otherwise } => {
                let flag = match self.resolve(condition, *pos, scope)? {
                    Resolved::Flag(flag) => flag,
                    Resolved::Toggle(toggle) => toggle.into(),
                    Resolved::Text(text) => text.map(|text| !text.is_empty() && &*text != "false"),
                    _ => return Err(error(*pos, format!("`{condition}` is not a flag"))),
                };
                let flag = if *negate { flag.map(|on| !on) } else { flag };
                // Check both branches now, so errors show before they open.
                self.check(then, scope)?;
                self.check(otherwise, scope)?;
                let markup = self.clone();
                let (then, otherwise, scope) = (then.clone(), otherwise.clone(), scope.clone());
                Ok(Built::Plan(keyed(flag, move |on: &bool| {
                    let branch = if *on { &then } else { &otherwise };
                    markup.branch(branch, &scope)
                })))
            }
            Ast::For { item, list, pos, body } => {
                let records = match self.resolve(list, *pos, scope)? {
                    Resolved::List(list) => list,
                    _ => return Err(error(*pos, format!("`{list}` is not a list"))),
                };
                let sample = scope.with(item, Rc::from([]));
                self.check(body, &sample)?;
                let markup = self.clone();
                let (item, body, scope) = (item.clone(), body.clone(), scope.clone());
                Ok(Built::Plan(map_keyed(
                    records,
                    // Fields are read once when an item is built: a record
                    // whose fields change is built again.
                    |record: &Record| -> Rc<str> { Rc::from(format!("{record:?}")) },
                    move |record: &Record| markup.branch(&body, &scope.with(&item, record.clone())),
                )))
            }
        }
    }

    /// Build a branch body; errors were checked when the page was built.
    fn branch(&self, nodes: &Rc<[Ast]>, scope: &Scope) -> Node {
        let plans: Vec<ChildrenPlan> = nodes
            .iter()
            .filter_map(|node| self.node(node, scope).ok().map(Built::plan))
            .collect();
        flexbox().style(style! { flex-direction: column; }).children(plans).into_node()
    }

    /// Resolve names in `nodes` without keeping what was built.
    fn check(&self, nodes: &Rc<[Ast]>, scope: &Scope) -> Result<(), MarkupError> {
        let owner = mue_core::scope::OwnedScope::new();
        owner.run(|| {
            for node in nodes.iter() {
                match node {
                    // Loop fields are unknown until there is a record.
                    Ast::Text(..) | Ast::Ref(..) if scope.has_items() => {}
                    _ => {
                        self.node(node, scope)?;
                    }
                }
            }
            Ok(())
        })
    }

    fn resolve(&self, name: &str, pos: Pos, scope: &Scope) -> Result<Resolved, MarkupError> {
        if let Some((item, field)) = name.split_once('.') {
            let Some(record) = scope.get(item) else {
                return Err(error(pos, format!("`{item}` is not a `for` item here")));
            };
            if record.is_empty() {
                // While checking a body: any field may exist.
                return Ok(Resolved::Text(Prop::Static(Rc::from(""))));
            }
            return record
                .iter()
                .find(|(key, _)| &**key == field)
                .map(|(_, value)| Resolved::Text(Prop::Static(value.clone())))
                .ok_or_else(|| error(pos, format!("`{item}` has no field `{field}`")));
        }
        let value = self.0.borrow().values.get(name).cloned();
        Ok(match value {
            Some(Value::Text(text)) => Resolved::Text(text),
            Some(Value::Flag(flag)) => Resolved::Flag(flag),
            Some(Value::Toggle(toggle)) => Resolved::Toggle(toggle),
            Some(Value::Number(number)) => Resolved::Number(number),
            Some(Value::List(list)) => Resolved::List(list),
            None => return Err(error(pos, format!("unknown value `{name}`"))),
        })
    }

    /// A text with `{name}` references, following the values it names.
    fn interpolate(&self, text: &str, pos: Pos, scope: &Scope) -> Result<Prop<Rc<str>>, MarkupError> {
        let mut parts: Vec<Prop<Rc<str>>> = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            if open > 0 {
                parts.push(Prop::Static(Rc::from(&rest[..open])));
            }
            let Some(close) = rest[open..].find('}') else {
                return Err(error(pos, "unclosed `{` in text"));
            };
            let name = rest[open + 1..open + close].trim();
            parts.push(match self.resolve(name, pos, scope)? {
                Resolved::Text(text) => text,
                Resolved::Number(number) => number.map(|n| Rc::from(n.to_string())),
                Resolved::Flag(flag) => flag.map(|on| Rc::from(on.to_string())),
                Resolved::Toggle(toggle) => toggle.map(|on| Rc::from(on.to_string())).into(),
                Resolved::List(_) => return Err(error(pos, format!("`{name}` is a list"))),
            });
            rest = &rest[open + close + 1..];
        }
        if !rest.is_empty() {
            parts.push(Prop::Static(Rc::from(rest)));
        }
        if parts.iter().all(|part| matches!(part, Prop::Static(_))) {
            let text: String = parts.iter().map(|part| part.get_clone_untracked().to_string()).collect();
            return Ok(Prop::Static(Rc::from(text)));
        }
        Ok(computed(move |_| -> Rc<str> {
            let text: String = parts.iter().map(|part| part.get_clone().to_string()).collect();
            Rc::from(text)
        })
        .into())
    }
}

enum Built {
    Node(Node),
    Plan(ChildrenPlan),
}

impl Built {
    fn plan(self) -> ChildrenPlan {
        match self {
            Built::Node(node) => join_children(node),
            Built::Plan(plan) => plan,
        }
    }
}

enum Resolved {
    Text(Prop<Rc<str>>),
    Flag(Prop<bool>),
    Toggle(Signal<bool>),
    Number(Prop<f32>),
    List(Prop<Rc<[Record]>>),
}

/// `for` items in scope.
#[derive(Clone, Default)]
struct Scope(Rc<Vec<(Rc<str>, Record)>>);

impl Scope {
    fn with(&self, name: &str, record: Record) -> Self {
        let mut items = (*self.0).clone();
        items.push((name.into(), record));
        Self(Rc::new(items))
    }

    fn get(&self, name: &str) -> Option<Record> {
        self.0.iter().rev().find(|(key, _)| &**key == name).map(|(_, record)| record.clone())
    }

    fn has_items(&self) -> bool {
        self.0.iter().any(|(_, record)| record.is_empty())
    }
}

/// A component's arguments, as markup wrote them. Read what the component
/// supports; an attribute nothing read is reported as unknown.
pub struct Args {
    markup: Markup,
    scope: Scope,
    pos: Pos,
    component: Rc<str>,
    positional: Vec<Arg>,
    named: Vec<(Rc<str>, Arg)>,
    used: Vec<Rc<str>>,
    style: Style,
    failure: Option<MarkupError>,
}

impl Args {
    fn take(&mut self, name: &str) -> Option<Arg> {
        let arg = self.named.iter().find(|(key, _)| &**key == name).map(|(_, arg)| arg.clone())?;
        self.used.push(name.into());
        Some(arg)
    }

    fn fail(&mut self, pos: Pos, message: String) {
        self.failure.get_or_insert(error(pos, message));
    }

    /// The style declarations and style attributes (`gap`, `width`,
    /// `height`, `padding`, `color`, `background`, `grow`), merged.
    pub fn style(&mut self) -> Style {
        let mut style = std::mem::take(&mut self.style);
        let length = |args: &mut Self, name: &str| args.number(name).map(|n| Size::Px(n.get_untracked()));
        if let Some(gap) = length(self, "gap") {
            style = style.gap(gap);
        }
        if let Some(width) = length(self, "width") {
            style = style.width(width);
        }
        if let Some(height) = length(self, "height") {
            style = style.height(height);
        }
        if let Some(padding) = length(self, "padding") {
            style = style.padding((padding,));
        }
        if let Some(grow) = self.number("grow") {
            style = style.flex_grow(grow);
        }
        for (name, background) in [("color", false), ("background", true)] {
            if let Some(Arg::Str(value, pos)) = self.take(name) {
                match parse_color(&value) {
                    Some(color) if background => style = style.background(Brush::Solid(color)),
                    Some(color) => style = style.color(Brush::Solid(color)),
                    None => self.fail(pos, format!("`{value}` is not a color")),
                }
            }
        }
        style
    }

    /// The `index`th positional argument as text (literals, `{value}`s, and
    /// `"..{value}.."` interpolation).
    pub fn text_at(&mut self, index: usize) -> Option<Prop<Rc<str>>> {
        let arg = self.positional.get(index).cloned()?;
        self.arg_text(arg)
    }

    /// A named argument as text.
    pub fn text(&mut self, name: &str) -> Option<Prop<Rc<str>>> {
        let arg = self.take(name)?;
        self.arg_text(arg)
    }

    fn arg_text(&mut self, arg: Arg) -> Option<Prop<Rc<str>>> {
        let result = match arg {
            Arg::Str(text, pos) => self.markup.interpolate(&text, pos, &self.scope),
            Arg::Num(n, _) => Ok(Prop::Static(Rc::from(n.to_string()))),
            Arg::Bool(on, _) => Ok(Prop::Static(Rc::from(on.to_string()))),
            Arg::Ref(name, pos) => self.markup.interpolate(&format!("{{{name}}}"), pos, &self.scope),
        };
        result.map_err(|e| self.failure.get_or_insert(e).clone()).ok()
    }

    /// A named argument as a flag (`true`, `false`, or `{flag}`).
    pub fn flag(&mut self, name: &str) -> Option<Prop<bool>> {
        match self.take(name)? {
            Arg::Bool(on, _) => Some(Prop::Static(on)),
            Arg::Ref(value, pos) => match self.markup.resolve(&value, pos, &self.scope) {
                Ok(Resolved::Flag(flag)) => Some(flag),
                Ok(Resolved::Toggle(toggle)) => Some(toggle.into()),
                Ok(_) => {
                    self.fail(pos, format!("`{value}` is not a flag"));
                    None
                }
                Err(e) => {
                    self.failure.get_or_insert(e);
                    None
                }
            },
            other => {
                self.fail(other.pos(), format!("`{name}` takes true, false, or a flag"));
                None
            }
        }
    }

    /// A named argument as a flag the component may change (`{toggle}`).
    pub fn toggle(&mut self, name: &str) -> Option<Signal<bool>> {
        match self.take(name)? {
            Arg::Ref(value, pos) => match self.markup.resolve(&value, pos, &self.scope) {
                Ok(Resolved::Toggle(toggle)) => Some(toggle),
                _ => {
                    self.fail(pos, format!("`{value}` is not a toggle"));
                    None
                }
            },
            // A literal starts a toggle of its own.
            Arg::Bool(on, _) => Some(signal(on)),
            other => {
                self.fail(other.pos(), format!("`{name}` takes a toggle"));
                None
            }
        }
    }

    /// A named argument as a number (a literal or `{number}`).
    pub fn number(&mut self, name: &str) -> Option<Prop<f32>> {
        match self.take(name)? {
            Arg::Num(n, _) => Some(Prop::Static(n)),
            Arg::Ref(value, pos) => match self.markup.resolve(&value, pos, &self.scope) {
                Ok(Resolved::Number(number)) => Some(number),
                _ => {
                    self.fail(pos, format!("`{value}` is not a number"));
                    None
                }
            },
            other => {
                self.fail(other.pos(), format!("`{name}` takes a number"));
                None
            }
        }
    }

    /// A named argument naming a registered action (`on_activate = "save"`).
    pub fn action(&mut self, name: &str) -> Option<Rc<dyn Fn()>> {
        match self.take(name)? {
            Arg::Str(action, pos) => {
                let found = self.markup.0.borrow().actions.get(action.as_ref()).cloned();
                if found.is_none() {
                    self.fail(pos, format!("unknown action `{action}`"));
                }
                found
            }
            other => {
                self.fail(other.pos(), format!("`{name}` takes an action name in quotes"));
                None
            }
        }
    }

    /// Fail unless the component got no children.
    pub fn no_children(&mut self, children: &[ChildrenPlan]) {
        if !children.is_empty() {
            let message = format!("`{}` takes no children", self.component);
            self.fail(self.pos, message);
        }
    }
}

/// Registers the built-in components on `markup`.
fn builtins(markup: &Markup) {
    let mut markup = markup.clone();
    macro_rules! container {
        ($name:literal, $builder:expr) => {
            markup.component($name, |args, children| {
                let style = args.style();
                Ok($builder.style(style).children(children).into_node())
            });
        };
    }
    container!("stack", stack());
    container!("vstack", vstack());
    container!("hstack", hstack());
    container!("wrap", wrap());
    container!("center", center());
    container!("box", flexbox());
    markup.component("text", |args, children| {
        args.no_children(&children);
        let content = args.text_at(0).unwrap_or_else(|| Prop::Static(Rc::from("")));
        let style = args.style();
        Ok(mue_macroquad::node::text(content).style(style).into_node())
    });
    markup.component("heading", |args, children| {
        args.no_children(&children);
        let content = args.text_at(0).unwrap_or_else(|| Prop::Static(Rc::from("")));
        let mut heading = heading(content.get_clone_untracked());
        if let Some(level) = args.number("level") {
            heading = heading.level(match level.get_untracked() as u8 {
                1 => HeadingLevel::H1,
                3 => HeadingLevel::H3,
                4 => HeadingLevel::H4,
                5 => HeadingLevel::H5,
                6 => HeadingLevel::H6,
                _ => HeadingLevel::H2,
            });
        }
        let style = args.style();
        Ok(heading.style(style).into_node())
    });
    markup.component("button", |args, children| {
        args.no_children(&children);
        let label = args.text_at(0).unwrap_or_else(|| Prop::Static(Rc::from("")));
        let mut button = button(label);
        if let Some(primary) = args.flag("primary") {
            button = button.primary(primary.get_untracked());
        }
        if let Some(Arg::Str(variant, pos)) = args.take("variant") {
            button = button.variant(match &*variant {
                "solid" => ButtonVariant::Solid,
                "subtle" => ButtonVariant::Subtle,
                "outline" => ButtonVariant::Outline,
                "ghost" => ButtonVariant::Ghost,
                "link" => ButtonVariant::Link,
                _ => {
                    args.fail(pos, format!("unknown variant `{variant}` (solid, subtle, outline, ghost, link)"));
                    ButtonVariant::Solid
                }
            });
        }
        if let Some(action) = args.action("on_activate") {
            button = button.on_activate(move || action());
        }
        let style = args.style();
        Ok(button.style(style).into_node())
    });
    markup.component("badge", |args, children| {
        args.no_children(&children);
        let label = args.text_at(0).unwrap_or_else(|| Prop::Static(Rc::from("")));
        let style = args.style();
        Ok(badge(label).style(style).into_node())
    });
    markup.component("switch", |args, children| {
        args.no_children(&children);
        let mut switch = switch();
        if let Some(label) = args.text_at(0) {
            switch = switch.label(label);
        }
        if let Some(checked) = args.toggle("checked") {
            switch = switch.checked(checked);
        }
        let style = args.style();
        Ok(switch.style(style).into_node())
    });
    markup.component("checkbox", |args, children| {
        args.no_children(&children);
        let mut checkbox = checkbox();
        if let Some(label) = args.text_at(0) {
            checkbox = checkbox.label(label);
        }
        if let Some(checked) = args.toggle("checked") {
            checkbox = checkbox.checked(checked);
        }
        let style = args.style();
        Ok(checkbox.style(style).into_node())
    });
    markup.component("progress", |args, children| {
        args.no_children(&children);
        let mut progress = progress();
        if let Some(value) = args.number("value") {
            progress = progress.value(value);
        }
        if let Some(max) = args.number("max") {
            progress = progress.max(max.get_untracked());
        }
        let style = args.style();
        Ok(progress.style(style).into_node())
    });
    markup.component("spinner", |args, children| {
        args.no_children(&children);
        let style = args.style();
        Ok(spinner().style(style).into_node())
    });
}

#[derive(Clone, Debug)]
enum Arg {
    Str(Rc<str>, Pos),
    Num(f32, Pos),
    Bool(bool, Pos),
    Ref(Rc<str>, Pos),
}

impl Arg {
    fn pos(&self) -> Pos {
        match self {
            Arg::Str(_, pos) | Arg::Num(_, pos) | Arg::Bool(_, pos) | Arg::Ref(_, pos) => *pos,
        }
    }
}

#[derive(Clone, Debug)]
struct StyleSource {
    text: Rc<str>,
    pos: Pos,
}

#[derive(Clone, Debug)]
enum Ast {
    Element {
        name: Rc<str>,
        pos: Pos,
        positional: Vec<Arg>,
        named: Vec<(Rc<str>, Arg)>,
        style: Option<StyleSource>,
        children: Rc<[Ast]>,
    },
    Text(Rc<str>, Pos),
    Ref(Rc<str>, Pos),
    If {
        negate: bool,
        condition: Rc<str>,
        pos: Pos,
        then: Rc<[Ast]>,
        otherwise: Rc<[Ast]>,
    },
    For {
        item: Rc<str>,
        list: Rc<str>,
        pos: Pos,
        body: Rc<[Ast]>,
    },
}

/// Parsed markup, built with [`Markup::instantiate`].
#[derive(Clone, Debug)]
pub struct Document(Rc<[Ast]>);

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(Rc<str>),
    Str(Rc<str>),
    Num(f32),
    /// The raw text of `style = { .. }`.
    Style(Rc<str>),
    Punct(char),
}

fn tokenize(source: &str) -> Result<Vec<(Tok, Pos)>, MarkupError> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let (mut i, mut line, mut column) = (0, 1, 1);
    let advance = |i: &mut usize, line: &mut usize, column: &mut usize, c: char| {
        *i += 1;
        if c == '\n' {
            *line += 1;
            *column = 1;
        } else {
            *column += 1;
        }
    };
    while i < chars.len() {
        let c = chars[i];
        let pos = (line, column);
        if c.is_whitespace() {
            advance(&mut i, &mut line, &mut column, c);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                { let ch = chars[i]; advance(&mut i, &mut line, &mut column, ch); }
            }
        } else if c == '"' {
            advance(&mut i, &mut line, &mut column, c);
            let mut text = String::new();
            loop {
                let Some(&c) = chars.get(i) else {
                    return Err(error(pos, "unclosed string"));
                };
                advance(&mut i, &mut line, &mut column, c);
                match c {
                    '"' => break,
                    '\\' => {
                        let Some(&escaped) = chars.get(i) else {
                            return Err(error(pos, "unclosed string"));
                        };
                        advance(&mut i, &mut line, &mut column, escaped);
                        text.push(match escaped {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                    }
                    c => text.push(c),
                }
            }
            tokens.push((Tok::Str(text.into()), pos));
        } else if c.is_ascii_digit() || (c == '-' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit())) {
            let start = i;
            advance(&mut i, &mut line, &mut column, c);
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                { let ch = chars[i]; advance(&mut i, &mut line, &mut column, ch); }
            }
            let text: String = chars[start..i].iter().collect();
            let value = text.parse().map_err(|_| error(pos, format!("`{text}` is not a number")))?;
            tokens.push((Tok::Num(value), pos));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                { let ch = chars[i]; advance(&mut i, &mut line, &mut column, ch); }
            }
            let name: String = chars[start..i].iter().collect();
            tokens.push((Tok::Ident(name.into()), pos));
            // `style = {` takes declarations, not markup.
            if &*tokens.last().unwrap().0.ident().unwrap() == "style" {
                let mut j = i;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if chars.get(j) == Some(&'=') {
                    let mut k = j + 1;
                    while k < chars.len() && chars[k].is_whitespace() {
                        k += 1;
                    }
                    if chars.get(k) == Some(&'{') {
                        while i <= j {
                            { let ch = chars[i]; advance(&mut i, &mut line, &mut column, ch); }
                        }
                        tokens.push((Tok::Punct('='), (line, column - 1)));
                        while i < k {
                            { let ch = chars[i]; advance(&mut i, &mut line, &mut column, ch); }
                        }
                        advance(&mut i, &mut line, &mut column, '{');
                        let body_pos = (line, column);
                        let start = i;
                        while i < chars.len() && chars[i] != '}' {
                            { let ch = chars[i]; advance(&mut i, &mut line, &mut column, ch); }
                        }
                        if i == chars.len() {
                            return Err(error(pos, "unclosed style block"));
                        }
                        let body: String = chars[start..i].iter().collect();
                        advance(&mut i, &mut line, &mut column, '}');
                        tokens.push((Tok::Style(body.into()), body_pos));
                    }
                }
            }
        } else if "(){}=,!;".contains(c) {
            advance(&mut i, &mut line, &mut column, c);
            tokens.push((Tok::Punct(c), pos));
        } else {
            return Err(error(pos, format!("unexpected `{c}`")));
        }
    }
    Ok(tokens)
}

impl Tok {
    fn ident(&self) -> Option<Rc<str>> {
        match self {
            Tok::Ident(name) => Some(name.clone()),
            _ => None,
        }
    }
}

struct Parser {
    tokens: Vec<(Tok, Pos)>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at).map(|(tok, _)| tok)
    }

    fn pos(&self) -> Pos {
        self.tokens
            .get(self.at)
            .or(self.tokens.last())
            .map_or((1, 1), |(_, pos)| *pos)
    }

    fn next(&mut self) -> Option<(Tok, Pos)> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn punct(&mut self, c: char) -> Result<(), MarkupError> {
        match self.next() {
            Some((Tok::Punct(p), _)) if p == c => Ok(()),
            Some((_, pos)) => Err(error(pos, format!("expected `{c}`"))),
            None => Err(error(self.pos(), format!("expected `{c}` before the end"))),
        }
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Punct(c)) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn name(&mut self) -> Result<(Rc<str>, Pos), MarkupError> {
        match self.next() {
            Some((Tok::Ident(name), pos)) => Ok((name, pos)),
            Some((_, pos)) => Err(error(pos, "expected a name")),
            None => Err(error(self.pos(), "expected a name before the end")),
        }
    }

    /// Nodes until `close` (or the end).
    fn nodes(&mut self, close: Option<char>) -> Result<Vec<Ast>, MarkupError> {
        let mut nodes = Vec::new();
        loop {
            match self.peek() {
                None if close.is_none() => return Ok(nodes),
                None => return Err(error(self.pos(), "expected `}` before the end")),
                Some(Tok::Punct(c)) if Some(*c) == close => {
                    self.at += 1;
                    return Ok(nodes);
                }
                _ => nodes.push(self.node()?),
            }
        }
    }

    fn block(&mut self) -> Result<Rc<[Ast]>, MarkupError> {
        self.punct('{')?;
        Ok(Rc::from(self.nodes(Some('}'))?))
    }

    fn node(&mut self) -> Result<Ast, MarkupError> {
        let (token, pos) = self.next().ok_or_else(|| error(self.pos(), "expected markup"))?;
        match token {
            Tok::Str(text) => Ok(Ast::Text(text, pos)),
            Tok::Punct('{') => {
                let (name, pos) = self.name()?;
                self.punct('}')?;
                Ok(Ast::Ref(name, pos))
            }
            Tok::Ident(keyword) if &*keyword == "if" => {
                let negate = self.eat('!');
                let (condition, pos) = self.name()?;
                let then = self.block()?;
                let otherwise = if self.peek().and_then(Tok::ident).as_deref() == Some("else") {
                    self.at += 1;
                    self.block()?
                } else {
                    Rc::from([])
                };
                Ok(Ast::If { negate, condition, pos, then, otherwise })
            }
            Tok::Ident(keyword) if &*keyword == "for" => {
                let (item, _) = self.name()?;
                match self.next() {
                    Some((Tok::Ident(word), _)) if &*word == "in" => {}
                    Some((_, pos)) => return Err(error(pos, "expected `in`")),
                    None => return Err(error(self.pos(), "expected `in`")),
                }
                let (list, pos) = self.name()?;
                let body = self.block()?;
                Ok(Ast::For { item, list, pos, body })
            }
            Tok::Ident(name) => {
                let mut positional = Vec::new();
                let mut named = Vec::new();
                let mut style = None;
                if self.eat('(') {
                    while !self.eat(')') {
                        let is_named = matches!(self.peek(), Some(Tok::Ident(_)))
                            && self.tokens.get(self.at + 1).map(|(tok, _)| tok) == Some(&Tok::Punct('='));
                        if is_named {
                            let (key, _) = self.name()?;
                            self.punct('=')?;
                            if let Some((Tok::Style(text), pos)) = self.tokens.get(self.at).cloned() {
                                self.at += 1;
                                style = Some(StyleSource { text, pos });
                            } else {
                                named.push((key, self.arg()?));
                            }
                        } else {
                            if !named.is_empty() {
                                return Err(error(self.pos(), "positional arguments come before named ones"));
                            }
                            positional.push(self.arg()?);
                        }
                        if !self.eat(',') && self.peek() != Some(&Tok::Punct(')')) {
                            return Err(error(self.pos(), "expected `,` or `)`"));
                        }
                    }
                }
                let children = if self.peek() == Some(&Tok::Punct('{')) { self.block()? } else { Rc::from([]) };
                Ok(Ast::Element { name, pos, positional, named, style, children })
            }
            _ => Err(error(pos, "expected a component, text, `{value}`, `if`, or `for`")),
        }
    }

    fn arg(&mut self) -> Result<Arg, MarkupError> {
        match self.next() {
            Some((Tok::Str(text), pos)) => Ok(Arg::Str(text, pos)),
            Some((Tok::Num(n), pos)) => Ok(Arg::Num(n, pos)),
            Some((Tok::Ident(word), pos)) if &*word == "true" => Ok(Arg::Bool(true, pos)),
            Some((Tok::Ident(word), pos)) if &*word == "false" => Ok(Arg::Bool(false, pos)),
            Some((Tok::Punct('{'), _)) => {
                let (name, pos) = self.name()?;
                self.punct('}')?;
                Ok(Arg::Ref(name, pos))
            }
            Some((_, pos)) => Err(error(pos, "expected a string, number, true, false, or `{value}`")),
            None => Err(error(self.pos(), "expected a value before the end")),
        }
    }
}

fn parse_length(value: &str) -> Option<Size> {
    let value = value.trim();
    if value == "auto" {
        return Some(Size::Auto);
    }
    let split = value.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number: f32 = number.parse().ok()?;
    Some(match unit {
        "" | "px" => Size::Px(number),
        "rem" => Size::Rem(number),
        "%" => Size::Percent(number),
        "vw" => Size::Vw(number),
        "vh" => Size::Vh(number),
        _ => return None,
    })
}

fn parse_color(value: &str) -> Option<Color> {
    let value = value.trim();
    match value {
        "white" => return Some(Color::WHITE),
        "black" => return Some(Color::new(0., 0., 0., 1.)),
        "transparent" => return Some(Color::new(0., 0., 0., 0.)),
        _ => {}
    }
    let hex = value.strip_prefix('#')?;
    let digit = |i: usize, len: usize| u8::from_str_radix(&hex[i..i + len], 16).ok();
    let (r, g, b, a) = match hex.len() {
        3 => (digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17, 255),
        6 => (digit(0, 2)?, digit(2, 2)?, digit(4, 2)?, 255),
        8 => (digit(0, 2)?, digit(2, 2)?, digit(4, 2)?, digit(6, 2)?),
        _ => return None,
    };
    Some(Color::from_rgba(r, g, b, a))
}

/// Declarations as `property: value;`, for common properties. Errors carry
/// the character offset of the declaration.
fn parse_style(source: &StyleSource) -> Result<Style, (usize, String)> {
    let mut style = Style::new();
    let mut offset = 0;
    for declaration in source.text.split(';') {
        let here = offset + declaration.len() - declaration.trim_start().len();
        offset += declaration.len() + 1;
        let declaration = declaration.trim();
        if declaration.is_empty() {
            continue;
        }
        let Some((property, value)) = declaration.split_once(':') else {
            return Err((here, format!("expected `property: value` in `{declaration}`")));
        };
        let (property, value) = (property.trim(), value.trim());
        let bad = || (here, format!("`{value}` is not a valid {property}"));
        let length = || parse_length(value).ok_or_else(bad);
        let lengths = || -> Result<Vec<Size>, (usize, String)> {
            value.split_whitespace().map(|part| parse_length(part).ok_or_else(bad)).collect()
        };
        let edges = |sizes: Vec<Size>| -> Result<(Size, Size, Size, Size), (usize, String)> {
            // CSS order: top, right, bottom, left.
            Ok(match sizes[..] {
                [all] => (all, all, all, all),
                [vertical, horizontal] => (vertical, horizontal, vertical, horizontal),
                [top, horizontal, bottom] => (top, horizontal, bottom, horizontal),
                [top, right, bottom, left] => (top, right, bottom, left),
                _ => return Err(bad()),
            })
        };
        let number = || value.parse::<f32>().map_err(|_| bad());
        let color = || parse_color(value).map(Brush::Solid).ok_or_else(bad);
        style = match property {
            "width" => style.width(length()?),
            "height" => style.height(length()?),
            "min-width" => style.min_width(length()?),
            "min-height" => style.min_height(length()?),
            "max-width" => style.max_width(length()?),
            "max-height" => style.max_height(length()?),
            "gap" => style.gap(length()?),
            "row-gap" => style.row_gap(length()?),
            "column-gap" => style.column_gap(length()?),
            "padding" | "margin" | "border-width" => {
                let (top, right, bottom, left) = edges(lengths()?)?;
                // Rect tuples are (left, top, bottom, right).
                match property {
                    "padding" => style.padding((left, top, bottom, right)),
                    "margin" => style.margin((left, top, bottom, right)),
                    _ => style.border((left, top, bottom, right)),
                }
            }
            "border-radius" => style.radius(length()?),
            "border-color" => style.border_color(color()?),
            "background" => style.background(color()?),
            "color" => style.color(color()?),
            "opacity" => style.opacity(number()?),
            "font-size" => style.font_size(match length()? {
                Size::Px(px) => FontSize::Px(px),
                Size::Rem(rem) => FontSize::Rem(rem),
                Size::Percent(percent) => FontSize::Percent(percent),
                _ => return Err(bad()),
            }),
            "font-weight" => style.font_weight(match value {
                "normal" => cosmic_text::Weight::NORMAL,
                "bold" => cosmic_text::Weight::BOLD,
                _ => cosmic_text::Weight(value.parse::<u16>().map_err(|_| bad())?),
            }),
            "flex" | "flex-grow" => style.flex_grow(number()?),
            "flex-shrink" => style.flex_shrink(number()?),
            "flex-basis" => style.flex_basis(length()?),
            "flex-direction" => style.flex_direction(match value {
                "row" => taffy::FlexDirection::Row,
                "column" => taffy::FlexDirection::Column,
                "row-reverse" => taffy::FlexDirection::RowReverse,
                "column-reverse" => taffy::FlexDirection::ColumnReverse,
                _ => return Err(bad()),
            }),
            "flex-wrap" => style.flex_wrap(match value {
                "wrap" => taffy::FlexWrap::Wrap,
                "nowrap" => taffy::FlexWrap::NoWrap,
                _ => return Err(bad()),
            }),
            "align-items" => style.align_items(Some(match value {
                "start" | "flex-start" => taffy::AlignItems::FlexStart,
                "end" | "flex-end" => taffy::AlignItems::FlexEnd,
                "center" => taffy::AlignItems::Center,
                "stretch" => taffy::AlignItems::Stretch,
                "baseline" => taffy::AlignItems::Baseline,
                _ => return Err(bad()),
            })),
            "justify-content" => style.justify_content(Some(match value {
                "start" | "flex-start" => taffy::JustifyContent::FlexStart,
                "end" | "flex-end" => taffy::JustifyContent::FlexEnd,
                "center" => taffy::JustifyContent::Center,
                "space-between" => taffy::JustifyContent::SpaceBetween,
                "space-around" => taffy::JustifyContent::SpaceAround,
                "space-evenly" => taffy::JustifyContent::SpaceEvenly,
                _ => return Err(bad()),
            })),
            _ => return Err((here, format!("unsupported property `{property}`"))),
        };
    }
    Ok(style)
}
