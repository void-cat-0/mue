//! Phira's event pages are written in a small layout language ("UML"): a
//! list of elements placed by expressions, evaluated again every frame so
//! they can move with the time (`t`) and the scroll offset (`o`). This is
//! the demo's own reading of it:
//!
//! - `let name = expr` and `global name = expr` (kept across frames;
//!   `global b = @btn` holds a button's state);
//! - `p(..) {text}`, `img(..)`, `r(..)`, `btn(..)`, and `col(..)` (a chart
//!   collection, drawn here as a card);
//! - `#>alpha(a: ..)`, `#>tr(dx: .., dy: ..)` and `#>pop`; `#>rot` and
//!   `#>mat` are read but not applied;
//! - `#>if expr`, `#>elif expr`, `#>else`, `#>fi`.
//!
//! Expressions have numbers, `[x, y, w, h]` rectangles (`r + d` grows one),
//! `+ - * / < <= > >= == !=`, the functions `sin cos tan abs exp ln sig step
//! floor ceil round max min clamp`, variables, and fields of rectangles
//! (`x y w h l t r b cx cy`) and buttons (`last count touching`). An element
//! with an `id` defines a variable holding its rectangle: text measures
//! itself, so its rectangle is the one it had the frame before.
//!
//! Coordinates are Phira units: the page is 2 wide, and y = 0 is one screen
//! down from the top of the scrolled content.

use std::{collections::HashMap, rc::Rc};

/// A value: a number, a rectangle, or a button's state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Var {
    Num(f32),
    Rect([f32; 4]),
    Button { last: f32, count: f32, touching: f32 },
}

impl Var {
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
    fn precedence(self) -> u8 {
        match self {
            Op::Mul | Op::Div => 3,
            Op::Add | Op::Sub => 2,
            _ => 1,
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
            // A text block; `}}` is a literal brace.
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
            out.push(Tok::Text(text.trim().to_string()));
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

#[derive(Clone, Debug)]
pub enum Item {
    Text(Config, Rc<str>),
    Image(Config),
    Rect(Config),
    Button(Config),
    Collection(Config),
    Let(Rc<str>, Expr),
    Alpha(Expr),
    Translate(Expr, Expr),
    /// `#>rot` and `#>mat`: their push is kept so `#>pop` pairs up.
    Ignored,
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
                    if self.peek() != Some(&Tok::Close) {
                        loop {
                            args.push(self.expr()?);
                            match self.next() {
                                Some(Tok::Comma) => continue,
                                Some(Tok::Close) => break,
                                found => return Err(format!("expected , or ), found {found:?}")),
                            }
                        }
                    } else {
                        self.next();
                    }
                    Ok(Expr::Call(name.into(), args))
                }
                _ => Ok(Expr::Var(name.into())),
            },
            found => Err(format!("expected a value, found {found:?}")),
        }
    }

    fn expr(&mut self) -> Result<Expr, String> {
        self.binary(0)
    }

    /// Precedence climbing over the binary operators.
    fn binary(&mut self, min: u8) -> Result<Expr, String> {
        let mut left = self.atom()?;
        while let Some(Tok::Op(op)) = self.peek().cloned() {
            if op.precedence() < min.max(1) {
                break;
            }
            self.next();
            let right = self.binary(op.precedence() + 1)?;
            left = Expr::Bin(Box::new(left), op, Box::new(right));
        }
        Ok(left)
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
                // A bare word that is not an expression's start (a scale
                // type) is text.
                Some(Tok::Ident(word))
                    if matches!(self.toks.get(self.at + 1), Some(Tok::Comma | Tok::Close))
                        && ["cropCenter", "inside", "fit"].contains(&word.as_str()) =>
                {
                    self.next();
                    Value::Str(word.into())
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
}

/// Parse a page.
pub fn parse(src: &str) -> Result<Doc, String> {
    let mut parser = Parser { toks: lex(src)?, at: 0 };
    let mut doc = Doc::default();
    while let Some(tok) = parser.next() {
        let Tok::Ident(word) = tok else {
            return Err(format!("expected an element, found {tok:?}"));
        };
        let item = match word.as_str() {
            "global" => {
                let name = parser.ident()?;
                parser.expect(Tok::Assign)?;
                doc.globals.push((name, parser.expr()?));
                continue;
            }
            "let" => {
                let name = parser.ident()?;
                parser.expect(Tok::Assign)?;
                Item::Let(name, parser.expr()?)
            }
            "p" => {
                let config = parser.config()?;
                Item::Text(config, parser.text()?)
            }
            "img" => Item::Image(parser.config()?),
            "r" => Item::Rect(parser.config()?),
            "btn" => Item::Button(parser.config()?),
            "col" => Item::Collection(parser.config()?),
            "#>alpha" => {
                let config = parser.config()?;
                Item::Alpha(expr_of(&config, "a").unwrap_or(Expr::Num(1.)))
            }
            "#>tr" => {
                let config = parser.config()?;
                Item::Translate(expr_of(&config, "dx").unwrap_or(Expr::Num(0.)), expr_of(&config, "dy").unwrap_or(Expr::Num(0.)))
            }
            "#>rot" | "#>mat" => {
                parser.config()?;
                Item::Ignored
            }
            "#>pop" => Item::Pop,
            "#>if" => Item::If(parser.expr()?),
            "#>elif" => Item::Elif(parser.expr()?),
            "#>else" => Item::Else,
            "#>fi" => Item::Fi,
            // Content for clients without version 2: the next element is
            // skipped.
            "#>if-no-v2" => {
                let mut skip = Parser { toks: parser.toks.clone(), at: parser.at };
                let rest = parse_one(&mut skip);
                parser.at = skip.at;
                rest?;
                continue;
            }
            other => return Err(format!("unknown element {other}")),
        };
        doc.items.push(item);
    }
    Ok(doc)
}

/// Skip one element (for `#>if-no-v2`).
fn parse_one(parser: &mut Parser) -> Result<(), String> {
    match parser.next() {
        Some(Tok::Ident(word)) if word == "let" || word == "global" => {
            parser.ident()?;
            parser.expect(Tok::Assign)?;
            parser.expr()?;
        }
        Some(Tok::Ident(word)) if word == "p" => {
            parser.config()?;
            parser.text()?;
        }
        Some(Tok::Ident(_)) => {
            parser.config()?;
        }
        found => return Err(format!("expected an element, found {found:?}")),
    }
    Ok(())
}

pub fn expr_of(config: &Config, key: &str) -> Option<Expr> {
    match config.get(key)? {
        Value::Expr(expr) => Some(expr.clone()),
        _ => None,
    }
}

pub fn str_of<'a>(config: &'a Config, key: &str) -> Option<&'a str> {
    match config.get(key)? {
        Value::Str(text) => Some(text),
        _ => None,
    }
}

pub fn bool_of(config: &Config, key: &str) -> Option<bool> {
    match config.get(key)? {
        Value::Bool(flag) => Some(*flag),
        _ => None,
    }
}

/// Variables while a frame is evaluated.
pub type Vars = HashMap<Rc<str>, Var>;

pub fn eval(expr: &Expr, vars: &Vars) -> Result<Var, String> {
    Ok(match expr {
        Expr::Num(n) => Var::Num(*n),
        Expr::Button => Var::Button { last: -1., count: 0., touching: 0. },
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
            let one = || args.first().copied().ok_or_else(|| format!("{name} takes an argument"));
            Var::Num(match &**name {
                "sin" => one()?.sin(),
                "cos" => one()?.cos(),
                "tan" => one()?.tan(),
                "abs" => one()?.abs(),
                "exp" => one()?.exp(),
                "ln" => one()?.ln(),
                "sig" => 1. / (1. + (-one()?).exp()),
                "floor" => one()?.floor(),
                "ceil" => one()?.ceil(),
                "round" => one()?.round(),
                "step" => match args.as_slice() {
                    [edge, x] => f32::from(x >= edge),
                    [x] => f32::from(*x >= 0.),
                    _ => return Err("step takes one or two arguments".into()),
                },
                "max" => args.iter().copied().reduce(f32::max).ok_or("max takes arguments")?,
                "min" => args.iter().copied().reduce(f32::min).ok_or("min takes arguments")?,
                "clamp" => match args.as_slice() {
                    [x, lo, hi] => x.max(*lo).min(*hi),
                    _ => return Err("clamp takes three arguments".into()),
                },
                other => return Err(format!("no function {other}")),
            })
        }
    })
}

/// A color as UML writes it: a name, `#rrggbb` or `#aarrggbb`, or `wN` /
/// `bN` for white or black at alpha N.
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

/// What one drawn element looks like this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub visible: bool,
    /// Text: the anchor point and anchor; others: the rectangle.
    pub rect: [f32; 4],
    pub anchor: [f32; 2],
    pub alpha: f32,
    pub size: f32,
    pub max_width: Option<f32>,
}

/// Evaluate a frame: where each item is (`None` for items that draw
/// nothing), with `inputs` (t, o, top, ...) and the rectangles text
/// measured last frame. Returns the content's bottom edge too.
pub fn frame(
    doc: &Doc,
    globals: &mut Vars,
    inputs: &[(&str, f32)],
    measured: &[Option<[f32; 2]>],
    buttons: &[Var],
) -> (Vec<Placed>, f32) {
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
    let mut stack: Vec<(f32, [f32; 2])> = Vec::new();
    let mut alpha = 1.;
    let mut shift = [0., 0.];
    let mut out = vec![Placed::default(); doc.items.len()];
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
        let result: Result<(), String> = (|| {
            match item {
                Item::If(cond) => {
                    let taken = active(&branches) && eval(cond, &vars)?.num()? > 0.;
                    branches.push(if !active(&branches) { Branch::Done } else if taken { Branch::Taken } else { Branch::Waiting });
                    return Ok(());
                }
                Item::Elif(cond) => {
                    if let Some(last) = branches.last().copied() {
                        let outer = active(&branches[..branches.len() - 1]);
                        let next = match last {
                            Branch::Waiting if outer && eval(cond, &vars)?.num()? > 0. => Branch::Taken,
                            Branch::Waiting => Branch::Waiting,
                            _ => Branch::Done,
                        };
                        *branches.last_mut().unwrap() = next;
                    }
                    return Ok(());
                }
                Item::Else => {
                    if let Some(last) = branches.last_mut() {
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
            let place = |r: [f32; 4]| [r[0] + shift[0], r[1] + shift[1], r[2], r[3]];
            match item {
                Item::Let(name, expr) => {
                    vars.insert(name.clone(), eval(expr, &vars)?);
                }
                Item::Alpha(a) => {
                    stack.push((alpha, shift));
                    alpha *= eval(a, &vars)?.num()?;
                }
                Item::Translate(dx, dy) => {
                    stack.push((alpha, shift));
                    shift = [shift[0] + eval(dx, &vars)?.num()?, shift[1] + eval(dy, &vars)?.num()?];
                }
                Item::Ignored => stack.push((alpha, shift)),
                Item::Pop => {
                    if let Some((a, s)) = stack.pop() {
                        alpha = a;
                        shift = s;
                    }
                }
                Item::Text(config, _) => {
                    let x = num(config, "x", 0., &vars)? + shift[0];
                    let y = num(config, "y", 0., &vars)? + shift[1];
                    let ax = num(config, "ax", 0., &vars)?;
                    let ay = num(config, "ay", 0., &vars)?;
                    let size = num(config, "size", 1., &vars)?;
                    let max_width = expr_of(config, "mw").map(|e| eval(&e, &vars).and_then(Var::num)).transpose()?;
                    let [w, h] = measured.get(k).copied().flatten().unwrap_or([0., size * 0.08]);
                    let r = [x - ax * w, y - ay * h, w, h];
                    out[k] = Placed { visible: true, rect: r, anchor: [ax, ay], alpha, size, max_width };
                    bottom = bottom.max(r[1] + r[3]);
                    if let Some(Value::Str(id)) = config.get("id") {
                        vars.insert(id.clone(), Var::Rect(r));
                    }
                }
                Item::Image(config) | Item::Rect(config) | Item::Collection(config) => {
                    let r = place(rect(config, &vars)?);
                    out[k] = Placed { visible: true, rect: r, alpha, ..Default::default() };
                    bottom = bottom.max(r[1] + r[3]);
                    if let Some(Value::Str(id)) = config.get("id") {
                        vars.insert(id.clone(), Var::Rect(r));
                    }
                }
                Item::Button(config) => {
                    let r = place(rect(config, &vars)?);
                    out[k] = Placed { visible: true, rect: r, alpha, ..Default::default() };
                    if let Some(Value::Str(id)) = config.get("id") {
                        let state = buttons.get(k).copied().unwrap_or(Var::Button { last: -1., count: 0., touching: 0. });
                        vars.insert(id.clone(), state);
                        globals.insert(id.clone(), state);
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(error) = result {
            // A broken element draws nothing; the rest of the page still does.
            out[k].visible = false;
            let _ = error;
        }
    }
    (out, bottom)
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
