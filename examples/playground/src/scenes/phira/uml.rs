//! Phira's event pages are written in a small layout language ("UML"): a
//! list of elements placed by expressions, evaluated again every frame so
//! they can move with the time (`t`) and the scroll offset (`o`). This
//! reads it as Phira does (`phira/src/uml.rs`):
//!
//! - `let name = expr` and `global name = expr` (a global keeps the value
//!   it last had across frames, so a `let` or an element with its name
//!   updates it; `global b = @btn` holds a button's state);
//! - `p(..) {text}`, `img(..)`, `r(..)`, `btn(..)`, and `col(..)` (a grid
//!   of a collection's charts);
//! - `#>alpha(a: ..)`, `#>tr(dx: .., dy: ..)`, `#>rot(angle: .., cx: ..,
//!   cy: ..)`, `#>mat(x00: .., ..)`, each undone by a `#>pop`;
//! - `#>if expr`, `#>elif expr`, `#>else`, `#>fi`, and `#>if-no-v2`, which
//!   skips the next element (content for older clients).
//!
//! Expressions have numbers, `[x, y, w, h]` rectangles (`r + d` grows one,
//! `r - d` shrinks it), `* /`, then `+ -`, then `< <= > >=`, then `== !=`
//! (each level left to right), the functions `sin cos tan abs exp ln atan2
//! sig` (the sign) `step(x, e)` (1 when x ≥ e) `floor ceil round max min
//! clamp`, variables, and fields of rectangles (`x y w h l t r b cx cy`) and
//! buttons (`last count touching`). An element with an `id` defines a
//! variable: its rectangle (before any transform), a button's state, or 0
//! for a collection. Text measures itself in layout, so its rectangle is
//! the one its node had the frame before. A failing element draws nothing
//! and the rest of the page still does (Phira stops the frame there).
//!
//! Configuration values that are bare words (`id: title`, `c: red`, `t:
//! fit`) are text, as Phira turns every value back into text before
//! reading it.
//!
//! Coordinates are Phira units: the page is 2 wide, and y = 0 is one screen
//! (`2 * top`) down from the top of the scrolled content. `$h` sets how far
//! the content reaches; otherwise its lowest rectangle does.

use std::{collections::HashMap, rc::Rc};

/// A value: a number, a rectangle, or a button's state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Var {
    Num(f32),
    Rect([f32; 4]),
    Button { last: f32, count: f32, touching: f32 },
}

impl Var {
    /// A button nobody has pressed (`@btn`).
    pub const BUTTON: Var = Var::Button { last: -1., count: 0., touching: 0. };

    fn num(self) -> Result<f32, String> {
        match self {
            Var::Num(n) => Ok(n),
            other => Err(format!("expected a number, got {other:?}")),
        }
    }

    pub fn rect(self) -> Result<[f32; 4], String> {
        match self {
            Var::Rect(r) => Ok(r),
            other => Err(format!("expected a rectangle, got {other:?}")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl Op {
    /// Phira's levels: lower binds tighter.
    fn precedence(self) -> u8 {
        match self {
            Op::Mul | Op::Div => 1,
            Op::Add | Op::Sub => 2,
            Op::Lt | Op::Le | Op::Gt | Op::Ge => 3,
            Op::Eq | Op::Ne => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f32),
    Var(Rc<str>),
    Field(Rc<str>, Rc<str>),
    Rect(Box<[Expr; 4]>),
    Call(Rc<str>, Vec<Expr>),
    Bin(Box<Expr>, Op, Box<Expr>),
    /// `@btn`, a button's state before it is drawn.
    Button,
}

impl Expr {
    /// Whether the expression reads variable `name`.
    fn reads(&self, name: &str) -> bool {
        match self {
            Expr::Num(_) | Expr::Button => false,
            Expr::Var(v) | Expr::Field(v, _) => &**v == name,
            Expr::Rect(parts) => parts.iter().any(|p| p.reads(name)),
            Expr::Call(_, args) => args.iter().any(|a| a.reads(name)),
            Expr::Bin(a, _, b) => a.reads(name) || b.reads(name),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Text(String),
    Quoted(String),
    Ident(String),
    Num(f32),
    Bool(bool),
    Open,
    Close,
    OpenBracket,
    CloseBracket,
    Comma,
    Colon,
    Assign,
    Dot,
    Op(Op),
}

/// A `{text}` block as Phira reads it: `}}` is a brace; spaces before the
/// text and anything after it go; text that starts on the next line loses
/// that line's indent on every line.
fn text_block(raw: &str) -> String {
    let s = raw.trim_start_matches(' ').trim_end();
    if s.starts_with('\n') {
        let indent: String = s.chars().take_while(|&c| c == '\n' || c == ' ' || c == '\t').collect();
        s[indent.len()..].replace(&indent, "\n")
    } else {
        s.to_string()
    }
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out: Vec<Tok> = Vec::new();
    let ident_start = |c: char| c.is_ascii_alphabetic() || c == '_' || c == '$' || c == '@';
    let ident_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '-';
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '#' {
            if chars.get(i + 1) == Some(&'>') {
                let start = i;
                i += 2;
                while i < chars.len() && ident_char(chars[i]) {
                    i += 1;
                }
                out.push(Tok::Ident(chars[start..i].iter().collect()));
            } else {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
        } else if c == '{' {
            let mut text = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => return Err("unclosed text block".into()),
                    Some('}') if chars.get(i + 1) == Some(&'}') => {
                        text.push('}');
                        i += 2;
                    }
                    Some('}') => {
                        i += 1;
                        break;
                    }
                    Some(&c) => {
                        text.push(c);
                        i += 1;
                    }
                }
            }
            out.push(Tok::Text(text_block(&text)));
        } else if c == '"' {
            let start = i + 1;
            i = start;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            out.push(Tok::Quoted(chars[start..i].iter().collect()));
            i += 1;
        } else if c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit))
            || (c == '-'
                && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit() || *n == '.')
                && !matches!(out.last(), Some(Tok::Num(_) | Tok::Ident(_) | Tok::Close | Tok::CloseBracket)))
        {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                i += 1;
                if i < chars.len() && (chars[i] == '+' || chars[i] == '-') {
                    i += 1;
                }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text: String = chars[start..i].iter().collect();
            out.push(Tok::Num(text.parse().map_err(|_| format!("bad number {text}"))?));
        } else if ident_start(c) {
            let start = i;
            i += 1;
            while i < chars.len() && ident_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push(match word.as_str() {
                "true" => Tok::Bool(true),
                "false" => Tok::Bool(false),
                _ => Tok::Ident(word),
            });
        } else {
            let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
            let (tok, len) = match two.as_str() {
                "<=" => (Tok::Op(Op::Le), 2),
                ">=" => (Tok::Op(Op::Ge), 2),
                "==" => (Tok::Op(Op::Eq), 2),
                "!=" => (Tok::Op(Op::Ne), 2),
                _ => (
                    match c {
                        '(' => Tok::Open,
                        ')' => Tok::Close,
                        '[' => Tok::OpenBracket,
                        ']' => Tok::CloseBracket,
                        ',' => Tok::Comma,
                        ':' => Tok::Colon,
                        '=' => Tok::Assign,
                        '.' => Tok::Dot,
                        '+' => Tok::Op(Op::Add),
                        '-' => Tok::Op(Op::Sub),
                        '*' => Tok::Op(Op::Mul),
                        '/' => Tok::Op(Op::Div),
                        '<' => Tok::Op(Op::Lt),
                        '>' => Tok::Op(Op::Gt),
                        other => return Err(format!("unexpected character {other:?}")),
                    },
                    1,
                ),
            };
            out.push(tok);
            i += len;
        }
    }
    Ok(out)
}

/// A configuration value: text, a flag, or an expression.
#[derive(Clone, Debug)]
pub enum Value {
    Str(Rc<str>),
    Bool(bool),
    Expr(Expr),
}

pub type Config = HashMap<Rc<str>, Value>;

/// A transform pushed by `#>tr`, `#>rot`, or `#>mat`.
#[derive(Clone, Debug)]
pub enum Transform {
    Translate(Expr, Expr),
    /// Angle (radians) and center.
    Rotate(Expr, Expr, Expr),
    /// `x00 x01 x03 x10 x11 x13` of `#>mat`'s 4 × 4 matrix: its part that
    /// acts on the page's plane.
    Matrix(Box<[Expr; 6]>),
}

#[derive(Clone, Debug)]
pub enum Item {
    Text(Config, Rc<str>),
    Image(Config),
    Rect(Config),
    Button(Config),
    Collection(Config),
    Let(Rc<str>, Expr),
    Alpha(Expr),
    Transform(Transform),
    Pop,
    If(Expr),
    Elif(Expr),
    Else,
    Fi,
}

/// A parsed page.
#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub items: Vec<Item>,
    pub globals: Vec<(Rc<str>, Expr)>,
    /// Whether anything reads the time (`t`) or the scroll offset (`o`):
    /// a page that does not is evaluated again only when what it reads
    /// changes.
    pub reads_time: bool,
    pub reads_offset: bool,
    /// Items drawn under a rotation or matrix (they need a node transform).
    pub turned: Vec<bool>,
}

/// Pages are parsed once and shared: the same page is the same value.
impl PartialEq for Doc {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn next(&mut self) -> Option<Tok> {
        let tok = self.toks.get(self.at).cloned();
        self.at += 1;
        tok
    }

    fn expect(&mut self, tok: Tok) -> Result<(), String> {
        match self.next() {
            Some(found) if found == tok => Ok(()),
            found => Err(format!("expected {tok:?}, found {found:?}")),
        }
    }

    fn ident(&mut self) -> Result<Rc<str>, String> {
        match self.next() {
            Some(Tok::Ident(name)) => Ok(name.into()),
            found => Err(format!("expected a name, found {found:?}")),
        }
    }

    fn atom(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Expr::Num(n)),
            Some(Tok::Op(Op::Sub)) => Ok(Expr::Bin(Box::new(Expr::Num(0.)), Op::Sub, Box::new(self.atom()?))),
            Some(Tok::Open) => {
                let inner = self.expr()?;
                self.expect(Tok::Close)?;
                Ok(inner)
            }
            Some(Tok::OpenBracket) => {
                let mut parts = Vec::new();
                for k in 0..4 {
                    parts.push(self.expr()?);
                    self.expect(if k < 3 { Tok::Comma } else { Tok::CloseBracket })?;
                }
                let [a, b, c, d]: [Expr; 4] = parts.try_into().map_err(|_| "a rectangle has four parts")?;
                Ok(Expr::Rect(Box::new([a, b, c, d])))
            }
            Some(Tok::Ident(name)) if name == "@btn" => Ok(Expr::Button),
            Some(Tok::Ident(name)) => match self.peek() {
                Some(Tok::Dot) => {
                    self.next();
                    Ok(Expr::Field(name.into(), self.ident()?))
                }
                Some(Tok::Open) => {
                    self.next();
                    let mut args = Vec::new();
                    loop {
                        args.push(self.expr()?);
                        match self.next() {
                            Some(Tok::Comma) => continue,
                            Some(Tok::Close) => break,
                            found => return Err(format!("expected , or ), found {found:?}")),
                        }
                    }
                    Ok(Expr::Call(name.into(), args))
                }
                _ => Ok(Expr::Var(name.into())),
            },
            found => Err(format!("expected a value, found {found:?}")),
        }
    }

    /// Phira's operator-precedence parse: operators of a lower or equal
    /// level on the stack apply first, so each level is left to right.
    fn expr(&mut self) -> Result<Expr, String> {
        let mut values = vec![self.atom()?];
        let mut ops: Vec<Op> = Vec::new();
        fn apply(values: &mut Vec<Expr>, op: Op) {
            let right = values.pop().unwrap();
            let left = values.pop().unwrap();
            values.push(Expr::Bin(Box::new(left), op, Box::new(right)));
        }
        while let Some(Tok::Op(op)) = self.peek().cloned() {
            self.next();
            while let Some(&last) = ops.last() {
                if last.precedence() > op.precedence() {
                    break;
                }
                apply(&mut values, last);
                ops.pop();
            }
            ops.push(op);
            values.push(self.atom()?);
        }
        while let Some(op) = ops.pop() {
            apply(&mut values, op);
        }
        Ok(values.pop().unwrap())
    }

    fn config(&mut self) -> Result<Config, String> {
        let mut config = Config::new();
        if self.peek() != Some(&Tok::Open) {
            return Ok(config);
        }
        self.next();
        if self.peek() == Some(&Tok::Close) {
            self.next();
            return Ok(config);
        }
        loop {
            let key = self.ident()?;
            self.expect(Tok::Colon)?;
            let value = match self.peek().cloned() {
                Some(Tok::Quoted(text)) => {
                    self.next();
                    Value::Str(text.into())
                }
                Some(Tok::Bool(flag)) => {
                    self.next();
                    Value::Bool(flag)
                }
                _ => Value::Expr(self.expr()?),
            };
            config.insert(key, value);
            match self.next() {
                Some(Tok::Comma) => continue,
                Some(Tok::Close) => break,
                found => return Err(format!("expected , or ), found {found:?}")),
            }
        }
        Ok(config)
    }

    fn text(&mut self) -> Result<Rc<str>, String> {
        match self.next() {
            Some(Tok::Text(text)) => Ok(text.into()),
            found => Err(format!("expected a {{text}} block, found {found:?}")),
        }
    }

    /// One element after its name.
    fn element(&mut self, word: &str) -> Result<Item, String> {
        let or = |config: &Config, key: &str, default: f32| expr_of(config, key).unwrap_or(Expr::Num(default));
        Ok(match word {
            "let" => {
                let name = self.ident()?;
                self.expect(Tok::Assign)?;
                Item::Let(name, self.expr()?)
            }
            "p" => {
                let config = self.config()?;
                Item::Text(config, self.text()?)
            }
            "img" => Item::Image(self.config()?),
            "r" => Item::Rect(self.config()?),
            "btn" => Item::Button(self.config()?),
            "col" => Item::Collection(self.config()?),
            "#>alpha" => Item::Alpha(or(&self.config()?, "a", 0.)),
            "#>tr" => {
                let config = self.config()?;
                Item::Transform(Transform::Translate(or(&config, "dx", 0.), or(&config, "dy", 0.)))
            }
            "#>rot" => {
                let config = self.config()?;
                Item::Transform(Transform::Rotate(or(&config, "angle", 0.), or(&config, "cx", 0.), or(&config, "cy", 0.)))
            }
            "#>mat" => {
                let config = self.config()?;
                let part = |key| or(&config, key, 0.);
                Item::Transform(Transform::Matrix(Box::new([part("x00"), part("x01"), part("x03"), part("x10"), part("x11"), part("x13")])))
            }
            "#>pop" => Item::Pop,
            "#>if" => Item::If(self.expr()?),
            "#>elif" => Item::Elif(self.expr()?),
            "#>else" => Item::Else,
            "#>fi" => Item::Fi,
            other => return Err(format!("unknown element {other}")),
        })
    }
}

/// Parse a page.
pub fn parse(src: &str) -> Result<Doc, String> {
    let mut parser = Parser { toks: lex(src)?, at: 0 };
    let mut doc = Doc::default();
    let mut skip_next = false;
    while let Some(tok) = parser.next() {
        let Tok::Ident(word) = tok else {
            return Err(format!("expected an element, found {tok:?}"));
        };
        if word == "#>if-no-v2" {
            skip_next = true;
            continue;
        }
        if word == "global" {
            let name = parser.ident()?;
            parser.expect(Tok::Assign)?;
            let value = parser.expr()?;
            if !std::mem::take(&mut skip_next) {
                doc.globals.push((name, value));
            }
            continue;
        }
        let item = parser.element(&word)?;
        if !std::mem::take(&mut skip_next) {
            doc.items.push(item);
        }
    }
    let reads = |name: &str| {
        doc.globals.iter().any(|(_, e)| e.reads(name))
            || doc.items.iter().any(|item| match item {
                Item::Text(c, _) | Item::Image(c) | Item::Rect(c) | Item::Button(c) | Item::Collection(c) => {
                    c.values().any(|v| matches!(v, Value::Expr(e) if e.reads(name)))
                }
                Item::Let(_, e) | Item::Alpha(e) | Item::If(e) | Item::Elif(e) => e.reads(name),
                Item::Transform(Transform::Translate(a, b)) => a.reads(name) || b.reads(name),
                Item::Transform(Transform::Rotate(a, b, c)) => a.reads(name) || b.reads(name) || c.reads(name),
                Item::Transform(Transform::Matrix(parts)) => parts.iter().any(|p| p.reads(name)),
                _ => false,
            })
    };
    doc.reads_time = reads("t");
    doc.reads_offset = reads("o");
    // Pushes nest; an item is turned while a rotation or matrix is pushed.
    let mut stack: Vec<bool> = Vec::new();
    for item in &doc.items {
        doc.turned.push(stack.iter().any(|t| *t));
        match item {
            Item::Alpha(_) | Item::Transform(Transform::Translate(..)) => stack.push(false),
            Item::Transform(_) => stack.push(true),
            Item::Pop => {
                stack.pop();
            }
            _ => {}
        }
    }
    Ok(doc)
}

pub fn expr_of(config: &Config, key: &str) -> Option<Expr> {
    match config.get(key)? {
        Value::Expr(expr) => Some(expr.clone()),
        _ => None,
    }
}

/// A text value: quoted, or a bare word (`id: title`, `t: fit`, `c: red`).
pub fn str_of<'a>(config: &'a Config, key: &str) -> Option<&'a str> {
    match config.get(key)? {
        Value::Str(text) => Some(text),
        Value::Expr(Expr::Var(word)) => Some(word),
        _ => None,
    }
}

pub fn bool_of(config: &Config, key: &str) -> Option<bool> {
    match config.get(key)? {
        Value::Bool(flag) => Some(*flag),
        _ => None,
    }
}

/// A whole number value (`cid: 55869`, `rn: 2`), as Phira reads them:
/// the expression's text parsed as an integer, so only plain numbers work.
pub fn int_of(config: &Config, key: &str) -> Option<i32> {
    match config.get(key)? {
        Value::Expr(Expr::Num(n)) if n.fract() == 0. => Some(*n as i32),
        Value::Str(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// Variables while a frame is evaluated.
pub type Vars = HashMap<Rc<str>, Var>;

pub fn eval(expr: &Expr, vars: &Vars) -> Result<Var, String> {
    Ok(match expr {
        Expr::Num(n) => Var::Num(*n),
        Expr::Button => Var::BUTTON,
        Expr::Var(name) => *vars.get(name).ok_or_else(|| format!("no variable {name}"))?,
        Expr::Field(name, field) => {
            match *vars.get(name).ok_or_else(|| format!("no variable {name}"))? {
                Var::Rect([x, y, w, h]) => Var::Num(match &**field {
                    "x" | "l" => x,
                    "y" | "t" => y,
                    "w" => w,
                    "h" => h,
                    "r" => x + w,
                    "b" => y + h,
                    "cx" => x + w / 2.,
                    "cy" => y + h / 2.,
                    other => return Err(format!("no field {other} on a rectangle")),
                }),
                Var::Button { last, count, touching } => Var::Num(match &**field {
                    "l" | "last" => last,
                    "c" | "cnt" | "count" => count,
                    "t" | "touching" => touching,
                    other => return Err(format!("no field {other} on a button")),
                }),
                Var::Num(_) => return Err(format!("{name} is a number")),
            }
        }
        Expr::Rect(parts) => {
            let mut r = [0.; 4];
            for (slot, part) in r.iter_mut().zip(parts.iter()) {
                *slot = eval(part, vars)?.num()?;
            }
            Var::Rect(r)
        }
        Expr::Bin(left, op, right) => {
            let left = eval(left, vars)?;
            let right = eval(right, vars)?.num()?;
            match left {
                Var::Rect([x, y, w, h]) => match op {
                    Op::Add => Var::Rect([x - right, y - right, w + 2. * right, h + 2. * right]),
                    Op::Sub => Var::Rect([x + right, y + right, w - 2. * right, h - 2. * right]),
                    _ => return Err("only + and - apply to a rectangle".into()),
                },
                Var::Num(x) => Var::Num(match op {
                    Op::Add => x + right,
                    Op::Sub => x - right,
                    Op::Mul => x * right,
                    Op::Div => x / right,
                    Op::Lt => f32::from(x < right),
                    Op::Le => f32::from(x <= right),
                    Op::Gt => f32::from(x > right),
                    Op::Ge => f32::from(x >= right),
                    Op::Eq => f32::from(x == right),
                    Op::Ne => f32::from(x != right),
                }),
                Var::Button { .. } => return Err("no arithmetic on a button".into()),
            }
        }
        Expr::Call(name, args) => {
            let args = args.iter().map(|arg| eval(arg, vars).and_then(Var::num)).collect::<Result<Vec<f32>, String>>()?;
            let one = |f: fn(f32) -> f32| match args.as_slice() {
                [x] => Ok(f(*x)),
                _ => Err(format!("{name} takes one argument")),
            };
            let two = |f: fn(f32, f32) -> f32| match args.as_slice() {
                [x, y] => Ok(f(*x, *y)),
                _ => Err(format!("{name} takes two arguments")),
            };
            Var::Num(match &**name {
                "sin" => one(f32::sin)?,
                "cos" => one(f32::cos)?,
                "tan" => one(f32::tan)?,
                "abs" => one(f32::abs)?,
                "exp" => one(f32::exp)?,
                "ln" => one(f32::ln)?,
                "sig" => one(f32::signum)?,
                "floor" => one(f32::floor)?,
                "ceil" => one(f32::ceil)?,
                "round" => one(f32::round)?,
                "atan2" => two(f32::atan2)?,
                "step" => two(|x, edge| if x < edge { 0. } else { 1. })?,
                "max" => args.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                "min" => args.iter().copied().fold(f32::INFINITY, f32::min),
                "clamp" => match args.as_slice() {
                    [x, lo, hi] if lo <= hi => x.clamp(*lo, *hi),
                    [_, _, _] => return Err("clamp's bounds are reversed".into()),
                    _ => return Err("clamp takes three arguments".into()),
                },
                other => return Err(format!("no function {other}")),
            })
        }
    })
}

/// A color as UML writes it: a name, `#rrggbb` or `#aarrggbb`, or `wN` /
/// `bN` for white or black at alpha N. Macroquad's named colors.
pub fn color(text: &str) -> [f32; 4] {
    let named = |r: f32, g: f32, b: f32| [r, g, b, 1.];
    match text {
        "white" => named(1., 1., 1.),
        "black" => named(0., 0., 0.),
        "red" => named(0.9, 0.16, 0.22),
        "blue" => named(0., 0.47, 0.95),
        "yellow" => named(0.99, 0.98, 0.),
        "green" => named(0., 0.89, 0.19),
        "gray" => named(0.51, 0.51, 0.51),
        _ => {
            if let Some(hex) = text.strip_prefix('#')
                && let Ok(value) = u32::from_str_radix(hex, 16)
            {
                let [a, r, g, b] = value.to_be_bytes();
                let a = if hex.len() == 6 { 255 } else { a };
                return [r as f32 / 255., g as f32 / 255., b as f32 / 255., a as f32 / 255.];
            }
            if let Some(alpha) = text.strip_prefix('w').and_then(|a| a.parse().ok()) {
                return [1., 1., 1., alpha];
            }
            if let Some(alpha) = text.strip_prefix('b').and_then(|a| a.parse().ok()) {
                return [0., 0., 0., alpha];
            }
            named(1., 1., 1.)
        }
    }
}

/// A 2D affine map `[a, b, c, d, e, f]`: x' = a·x + c·y + e, y' = b·x + d·y + f.
pub type Affine = [f32; 6];

pub const IDENTITY: Affine = [1., 0., 0., 1., 0., 0.];

/// `m` after `n` (`m · n`).
fn compose(m: Affine, n: Affine) -> Affine {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

/// Where `m` takes the point `p`.
pub fn apply(m: Affine, [x, y]: [f32; 2]) -> [f32; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}

/// The part of a line box below the baseline in Phira's text: the descent
/// of Noto Sans (293 of its 1362 units from ascent to descent).
pub const DESCENT: f32 = 293. / 1362.;

/// What one drawn element looks like this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub visible: bool,
    /// Its rectangle; text: where its line box starts and its size.
    pub rect: [f32; 4],
    pub alpha: f32,
    /// Text: its size, and the width it wraps or is cut at.
    pub size: f32,
    pub max_width: Option<f32>,
    /// A rectangle's corner radius; a collection's row height.
    pub extra: f32,
    /// A transform beyond moving (a rotation or a mirrored image), around
    /// the page's origin; `rect` is then before it.
    pub matrix: Option<Affine>,
}

/// A frame of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub placed: Vec<Placed>,
    /// How far down the content reaches.
    pub bottom: f32,
    /// Elements that failed this frame, and why.
    pub errors: Vec<(usize, Rc<str>)>,
}

/// Evaluate a frame with `inputs` (t, o, top, joined), the size each text
/// measured last frame (its width and line boxes' height, `None` before it
/// has been laid out), and the buttons' states. `globals` carries the
/// globals from frame to frame.
pub fn frame(doc: &Doc, globals: &mut Vars, inputs: &[(&str, f32)], measured: &[Option<[f32; 2]>], buttons: &[Var]) -> Frame {
    let mut vars: Vars = globals.clone();
    for (name, value) in inputs {
        vars.insert(Rc::from(*name), Var::Num(*value));
    }
    vars.insert(Rc::from("version"), Var::Num(2.));
    #[derive(Clone, Copy, PartialEq)]
    enum Branch {
        Taken,
        Waiting,
        Done,
    }
    let mut branches = vec![Branch::Taken];
    let mut stack: Vec<(f32, Affine)> = Vec::new();
    let mut alpha = 1.;
    let mut matrix = IDENTITY;
    let mut out = Frame { placed: vec![Placed::default(); doc.items.len()], ..Default::default() };
    let mut bottom = 0_f32;
    let active = |branches: &[Branch]| branches.iter().all(|b| *b == Branch::Taken);
    for (k, item) in doc.items.iter().enumerate() {
        let num = |config: &Config, key: &str, default: f32, vars: &Vars| {
            expr_of(config, key).map_or(Ok(default), |expr| eval(&expr, vars).and_then(Var::num))
        };
        let rect = |config: &Config, vars: &Vars| -> Result<[f32; 4], String> {
            let expr = expr_of(config, "r").ok_or("no r")?;
            eval(&expr, vars)?.rect()
        };
        // An element's rectangle under the transforms: moved, or kept with
        // a matrix (mirrored when its width or height is negative).
        let place = |r: [f32; 4], mirror: bool, matrix: Affine| -> ([f32; 4], Option<Affine>) {
            let [mut x, mut y, mut w, mut h] = r;
            let mut m = matrix;
            if mirror && (w < 0. || h < 0.) {
                let (sx, sy) = (w.signum(), h.signum());
                let [cx, cy] = [x + w / 2., y + h / 2.];
                m = compose(m, [sx, 0., 0., sy, cx - sx * cx, cy - sy * cy]);
            }
            if w < 0. {
                x += w;
                w = -w;
            }
            if h < 0. {
                y += h;
                h = -h;
            }
            if m[..4] == IDENTITY[..4] { ([x + m[4], y + m[5], w, h], None) } else { ([x, y, w, h], Some(m)) }
        };
        let result: Result<(), String> = (|| {
            match item {
                Item::If(cond) => {
                    let state = if !active(&branches) {
                        Branch::Done
                    } else if eval(cond, &vars)?.num()? > 0. {
                        Branch::Taken
                    } else {
                        Branch::Waiting
                    };
                    branches.push(state);
                    return Ok(());
                }
                Item::Elif(cond) => {
                    if branches.len() > 1 {
                        let outer = active(&branches[..branches.len() - 1]);
                        let next = match branches.last().copied() {
                            Some(Branch::Waiting) if outer && eval(cond, &vars)?.num()? > 0. => Branch::Taken,
                            Some(Branch::Waiting) => Branch::Waiting,
                            _ => Branch::Done,
                        };
                        *branches.last_mut().unwrap() = next;
                    }
                    return Ok(());
                }
                Item::Else => {
                    if branches.len() > 1
                        && let Some(last) = branches.last_mut()
                    {
                        *last = if *last == Branch::Waiting { Branch::Taken } else { Branch::Done };
                    }
                    return Ok(());
                }
                Item::Fi => {
                    if branches.len() > 1 {
                        branches.pop();
                    }
                    return Ok(());
                }
                _ => {}
            }
            if !active(&branches) {
                return Ok(());
            }
            let id = |config: &Config| str_of(config, "id").map(Rc::<str>::from);
            match item {
                Item::Let(name, expr) => {
                    vars.insert(name.clone(), eval(expr, &vars)?);
                }
                Item::Alpha(a) => {
                    stack.push((alpha, matrix));
                    alpha *= eval(a, &vars)?.num()?;
                }
                Item::Transform(transform) => {
                    let n = |e: &Expr| eval(e, &vars).and_then(Var::num);
                    let layer = match transform {
                        Transform::Translate(dx, dy) => [1., 0., 0., 1., n(dx)?, n(dy)?],
                        Transform::Rotate(angle, cx, cy) => {
                            let (sin, cos) = n(angle)?.sin_cos();
                            let (cx, cy) = (n(cx)?, n(cy)?);
                            [cos, sin, -sin, cos, cx - cos * cx + sin * cy, cy - sin * cx - cos * cy]
                        }
                        Transform::Matrix(p) => [n(&p[0])?, n(&p[3])?, n(&p[1])?, n(&p[4])?, n(&p[2])?, n(&p[5])?],
                    };
                    stack.push((alpha, matrix));
                    matrix = compose(matrix, layer);
                }
                Item::Pop => {
                    if let Some((a, m)) = stack.pop() {
                        alpha = a;
                        matrix = m;
                    }
                }
                Item::Text(config, _) => {
                    let x = num(config, "x", 0., &vars)?;
                    let y = num(config, "y", 0., &vars)?;
                    let ax = num(config, "ax", 0., &vars)?;
                    let ay = num(config, "ay", 0., &vars)?;
                    let size = num(config, "size", 1., &vars)?;
                    let max_width = expr_of(config, "mw").map(|e| eval(&e, &vars).and_then(Var::num)).transpose()?;
                    // With a baseline (the default) the rectangle ends at
                    // the last line's baseline.
                    let baseline = bool_of(config, "bl").unwrap_or(true);
                    let (w, h, shown) = match measured.get(k).copied().flatten() {
                        Some([w, h]) => (w, h - if baseline { DESCENT * 0.08 * size } else { 0. }, alpha),
                        None => (0., 0., 0.),
                    };
                    let r = [x - ax * w, y - ay * h, w, h];
                    let (drawn, m) = place(r, false, matrix);
                    out.placed[k] = Placed { visible: true, rect: drawn, alpha: shown, size, max_width, matrix: m, ..Default::default() };
                    bottom = bottom.max(r[1] + r[3]);
                    if let Some(id) = id(config) {
                        vars.insert(id, Var::Rect(r));
                    }
                }
                Item::Image(config) | Item::Rect(config) => {
                    let r = rect(config, &vars)?;
                    let radius = if matches!(item, Item::Rect(_)) { num(config, "rad", 0., &vars)? } else { 0. };
                    let (drawn, m) = place(r, matches!(item, Item::Image(_)), matrix);
                    out.placed[k] = Placed { visible: true, rect: drawn, alpha, extra: radius, matrix: m, ..Default::default() };
                    bottom = bottom.max(r[1] + r[3]);
                    if let Some(id) = id(config) {
                        vars.insert(id, Var::Rect(r));
                    }
                }
                Item::Collection(config) => {
                    let r = rect(config, &vars)?;
                    let row_height = num(config, "rh", 0.3, &vars)?;
                    let (drawn, m) = place(r, false, matrix);
                    out.placed[k] = Placed { visible: true, rect: drawn, alpha, extra: row_height, matrix: m, ..Default::default() };
                    if let Some(id) = id(config) {
                        vars.insert(id, Var::Num(0.));
                    }
                }
                Item::Button(config) => {
                    let r = rect(config, &vars)?;
                    let (drawn, m) = place(r, false, matrix);
                    out.placed[k] = Placed { visible: true, rect: drawn, alpha, matrix: m, ..Default::default() };
                    if let Some(id) = id(config) {
                        vars.insert(id, buttons.get(k).copied().unwrap_or(Var::BUTTON));
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(error) = result {
            out.placed[k].visible = false;
            out.errors.push((k, error.into()));
        }
    }
    for (name, _) in &doc.globals {
        if let Some(value) = vars.get(name) {
            globals.insert(name.clone(), *value);
        }
    }
    out.bottom = match vars.get("$h") {
        Some(Var::Num(h)) => *h,
        _ => bottom,
    };
    out
}

/// The globals of a page, evaluated once.
pub fn globals(doc: &Doc, inputs: &[(&str, f32)]) -> Vars {
    let mut vars = Vars::new();
    for (name, value) in inputs {
        vars.insert(Rc::from(*name), Var::Num(*value));
    }
    let mut globals = Vars::new();
    for (name, expr) in &doc.globals {
        if let Ok(value) = eval(expr, &vars) {
            vars.insert(name.clone(), value);
            globals.insert(name.clone(), value);
        }
    }
    globals
}
