//! `view!`: a markup-like way to write a tree of builders.
//!
//! The grammar is deliberately small and declarative (elements, attributes,
//! children, conditions, keyed lists) so that the same structure can later be
//! read from a file at runtime against a registry of components.
//!
//! ```text
//! node      := element | text | `{` expr `}` | macro | if | for
//! element   := path [ `(` args `)` ] [ `{` node* `}` ]
//! args      := ( expr | ident `=` expr | `style` `=` `{` declarations `}` ),*
//! text      := string literal
//! macro     := path `!` ( `(` .. `)` | `[` .. `]` | `{` .. `}` )
//! if        := `if` expr `{` node* `}` [ `else` `{` node* `}` ]
//! for       := `for` pat `in` expr [ `;` `key` `=` expr ] `{` node* `}`
//! ```
//!
//! An element calls `path(positional args)`, then a method per named
//! argument (`gap = 8` becomes `.gap(8)`), then `.children(..)` with its
//! child nodes. `style = { .. }` takes `style!` declarations.

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote};
use syn::{
    Expr, Ident, LitStr, Pat, Path, Result, Token, braced, bracketed, parenthesized,
    parse::{Parse, ParseStream},
    token,
};

pub struct View(Vec<ViewNode>);

// Parsed once per macro call; the size of a variant does not matter.
#[allow(clippy::large_enum_variant)]
enum ViewNode {
    Element {
        path: Path,
        positional: Vec<Expr>,
        named: Vec<(Ident, TokenStream)>,
        children: Option<Vec<ViewNode>>,
    },
    Text(LitStr),
    Expr(Expr),
    Macro(TokenStream),
    If {
        condition: Expr,
        then: Vec<ViewNode>,
        otherwise: Option<Vec<ViewNode>>,
    },
    For {
        pat: Pat,
        list: Expr,
        key: Option<Expr>,
        body: Vec<ViewNode>,
    },
}

impl Parse for View {
    fn parse(input: ParseStream) -> Result<Self> {
        Ok(Self(parse_nodes(input)?))
    }
}

fn parse_nodes(input: ParseStream) -> Result<Vec<ViewNode>> {
    let mut nodes = Vec::new();
    while !input.is_empty() {
        nodes.push(parse_node(input)?);
    }
    Ok(nodes)
}

fn parse_block(input: ParseStream) -> Result<Vec<ViewNode>> {
    let content;
    braced!(content in input);
    parse_nodes(&content)
}

/// An expression up to a `{` that opens a block (as after `if` and `in`).
fn parse_head_expr(input: ParseStream) -> Result<Expr> {
    Expr::parse_without_eager_brace(input)
}

fn parse_node(input: ParseStream) -> Result<ViewNode> {
    if input.peek(LitStr) {
        return Ok(ViewNode::Text(input.parse()?));
    }
    if input.peek(token::Brace) {
        let content;
        braced!(content in input);
        return Ok(ViewNode::Expr(content.parse()?));
    }
    if input.peek(Token![if]) {
        input.parse::<Token![if]>()?;
        let condition = parse_head_expr(input)?;
        let then = parse_block(input)?;
        let otherwise = if input.peek(Token![else]) {
            input.parse::<Token![else]>()?;
            Some(parse_block(input)?)
        } else {
            None
        };
        return Ok(ViewNode::If {
            condition,
            then,
            otherwise,
        });
    }
    if input.peek(Token![for]) {
        input.parse::<Token![for]>()?;
        let pat = Pat::parse_single(input)?;
        input.parse::<Token![in]>()?;
        let list = parse_head_expr(input)?;
        let key = if input.peek(Token![;]) {
            input.parse::<Token![;]>()?;
            let name: Ident = input.parse()?;
            if name != "key" {
                return Err(syn::Error::new(name.span(), "expected `key = expression`"));
            }
            input.parse::<Token![=]>()?;
            Some(parse_head_expr(input)?)
        } else {
            None
        };
        let body = parse_block(input)?;
        return Ok(ViewNode::For {
            pat,
            list,
            key,
            body,
        });
    }
    let path: Path = input.parse()?;
    if input.peek(Token![!]) {
        input.parse::<Token![!]>()?;
        let content;
        let delimiter = if input.peek(token::Paren) {
            parenthesized!(content in input);
            proc_macro2::Delimiter::Parenthesis
        } else if input.peek(token::Bracket) {
            bracketed!(content in input);
            proc_macro2::Delimiter::Bracket
        } else {
            braced!(content in input);
            proc_macro2::Delimiter::Brace
        };
        let body: TokenStream = content.parse()?;
        let group = proc_macro2::Group::new(delimiter, body);
        return Ok(ViewNode::Macro(quote!(#path ! #group)));
    }
    let mut positional = Vec::new();
    let mut named = Vec::new();
    if input.peek(token::Paren) {
        let content;
        parenthesized!(content in input);
        while !content.is_empty() {
            let is_named = content.peek(Ident) && content.peek2(Token![=]) && !content.peek2(Token![==]);
            if is_named {
                let name: Ident = content.parse()?;
                content.parse::<Token![=]>()?;
                if name == "style" && content.peek(token::Brace) {
                    let declarations;
                    braced!(declarations in content);
                    let style = crate::style::parse_declarations(
                        &declarations,
                        &crate::paths::host()?,
                    )?
                    .expand()?;
                    named.push((name, style));
                } else {
                    let value: Expr = content.parse()?;
                    named.push((name, value.into_token_stream()));
                }
            } else {
                if !named.is_empty() {
                    return Err(content.error("positional arguments come before named ones"));
                }
                positional.push(content.parse()?);
            }
            if !content.is_empty() {
                content.parse::<Token![,]>()?;
            }
        }
    }
    let children = if input.peek(token::Brace) {
        Some(parse_block(input)?)
    } else {
        None
    };
    Ok(ViewNode::Element {
        path,
        positional,
        named,
        children,
    })
}

impl View {
    pub fn expand(self) -> Result<TokenStream> {
        let host = crate::paths::host()?;
        match self.0.len() {
            0 => Ok(quote!(())),
            1 => self.0.into_iter().next().unwrap().expand(&host),
            _ => children(self.0, &host),
        }
    }
}

/// Child nodes as one `IntoChildren` value: nested tuples of at most eight.
fn children(nodes: Vec<ViewNode>, host: &TokenStream) -> Result<TokenStream> {
    let mut items = nodes
        .into_iter()
        .map(|node| node.expand(host))
        .collect::<Result<Vec<_>>>()?;
    while items.len() > 8 {
        items = items
            .chunks(8)
            .map(|chunk| quote!((#(#chunk,)*)))
            .collect();
    }
    Ok(quote!((#(#items,)*)))
}

/// One node from a branch or loop body: a single node as is, several as a
/// transparent container.
fn single(nodes: Vec<ViewNode>, host: &TokenStream) -> Result<TokenStream> {
    if nodes.len() == 1 {
        let node = nodes.into_iter().next().unwrap().expand(host)?;
        Ok(quote!(#host::node::IntoNode::into_node(#node)))
    } else {
        let children = children(nodes, host)?;
        Ok(quote!(#host::node::IntoNode::into_node(
            #host::style::Styleable::children(#host::node::flexbox(), #children)
        )))
    }
}

impl ViewNode {
    fn expand(self, host: &TokenStream) -> Result<TokenStream> {
        Ok(match self {
            ViewNode::Text(text) => quote!(#host::node::text(#text)),
            ViewNode::Expr(expr) => quote!((#expr)),
            ViewNode::Macro(call) => call,
            ViewNode::Element {
                path,
                positional,
                named,
                children: kids,
            } => {
                let mut tokens = quote!(#path(#(#positional),*));
                for (name, value) in named {
                    let method = format_ident!("{}", name, span = name.span());
                    tokens = quote!(#tokens.#method(#value));
                }
                if let Some(kids) = kids {
                    let kids = children(kids, host)?;
                    tokens = quote!(#host::style::Styleable::children(#tokens, #kids));
                }
                tokens
            }
            ViewNode::If {
                condition,
                then,
                otherwise,
            } => {
                let then = single(then, host)?;
                match otherwise {
                    None => quote!(#host::node::when(#condition, move || #then)),
                    Some(otherwise) => {
                        let otherwise = single(otherwise, host)?;
                        let on = Ident::new("__on", Span::mixed_site());
                        quote!(#host::node::keyed(#condition, move |#on: &bool| {
                            if *#on { #then } else { #otherwise }
                        }))
                    }
                }
            }
            ViewNode::For {
                pat,
                list,
                key,
                body,
            } => {
                let body = single(body, host)?;
                let item = Ident::new("__item", Span::mixed_site());
                let key = match key {
                    Some(key) => quote!(move |#item: &_| { let #pat = #item; #key }),
                    // Without a key, items are identified by their position.
                    None => {
                        return Err(syn::Error::new(
                            Span::call_site(),
                            "a `for` list needs `; key = expression` to identify its items",
                        ));
                    }
                };
                quote!(#host::node::map_keyed(#list, #key, move |#item: &_| { let #pat = #item; #body }))
            }
        })
    }
}
