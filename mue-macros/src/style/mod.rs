//! style declarations lowered to the renderer's typed, reactive style properties.
use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{format_ident, quote};
use syn::{
    Ident, LitFloat, LitInt, LitStr, Result, Token, braced,
    ext::IdentExt,
    parenthesized,
    parse::{discouraged::Speculative, Parse, ParseStream},
    visit_mut::VisitMut,
};

mod box_model;
mod color;
mod grid;
mod layout;
mod motion;
mod paint;
mod text;
mod token;
mod values;

use color::*;
use token::*;
use values::*;

pub struct Declarations(Vec<TokenStream>);

impl Parse for Declarations {
    fn parse(input: ParseStream) -> Result<Self> {
        let host = crate::paths::host()?;
        parse_declarations(input, &host)
    }
}

impl Declarations {
    pub fn expand(self) -> Result<TokenStream> {
        let host = crate::paths::host()?;
        let style = Ident::new("__style", Span::mixed_site());
        let storage = Ident::new("__style_storage", Span::mixed_site());
        let statements = self.0;
        Ok(quote!({
            use #host::style::{Styleable as _, StyleableExt as _};
            let mut #storage = #host::style::Style::new();
            {
                let mut #style = &mut #storage;
                #(#style = #statements;)*
            }
            #storage
        }))
    }
}

pub(super) fn property(input: ParseStream) -> Result<(String, Span)> {
    let first = Ident::parse_any(input)?;
    let mut name = first.to_string().replace('_', "-");
    while input.peek(Token![-]) {
        input.parse::<Token![-]>()?;
        name.push('-');
        name.push_str(&Ident::parse_any(input)?.to_string());
    }
    Ok((name, first.span()))
}

pub(super) fn expression(input: ParseStream) -> Result<Option<TokenStream>> {
    if !input.peek(syn::token::Brace) {
        return Ok(None);
    }
    let content;
    braced!(content in input);
    let value: syn::Expr = content.parse()?;
    if !content.is_empty() {
        return Err(content.error("expected one Rust expression"));
    }
    Ok(Some(quote!(#value)))
}

pub(super) fn setter(method: &str, value: TokenStream) -> TokenStream {
    let style = Ident::new("__style", Span::mixed_site());
    let method = format_ident!("{method}");
    quote!(#style.#method(#value))
}

pub(super) fn end(input: ParseStream) -> bool {
    input.is_empty() || input.peek(Token![;])
}

pub(super) fn parse_declarations(input: ParseStream, host: &TokenStream) -> Result<Declarations> {
    let mut result = Vec::new();
    // State blocks apply after every plain declaration, whatever their order,
    // so they switch from the final base values.
    let mut states = Vec::new();
    while !input.is_empty() {
        if let Some(state) = state_block(input, host)? {
            states.push(state);
            continue;
        }
        let (name, span) = property(input)?;
        input.parse::<Token![:]>()?;
        let method = name.replace('-', "_");
        let statement = declaration(&name, span, &method, input, host)?
            .ok_or_else(|| syn::Error::new(span, format!("unsupported style property `{name}`")))?;
        result.push(statement);
        if !input.is_empty() {
            input.parse::<Token![;]>()?;
        }
    }
    result.extend(states);
    Ok(Declarations(result))
}

/// `hover { .. }`, `pressed { .. }`, `focus { .. }`, `focus-visible { .. }`,
/// or `when {condition} { .. }`: declarations that apply while the state holds.
fn state_block(input: ParseStream, host: &TokenStream) -> Result<Option<TokenStream>> {
    let fork = input.fork();
    let Ok(first) = Ident::parse_any(&fork) else {
        return Ok(None);
    };
    let mut name = first.to_string();
    if name == "focus" && fork.peek(Token![-]) {
        fork.parse::<Token![-]>()?;
        name.push('-');
        name.push_str(&Ident::parse_any(&fork)?.to_string());
    }
    let condition = if name == "when" {
        if !fork.peek(syn::token::Brace) {
            return Ok(None);
        }
        let content;
        braced!(content in fork);
        Some(content.parse::<syn::Expr>()?)
    } else {
        None
    };
    let method = match name.as_str() {
        "hover" => "hover_style",
        "pressed" => "pressed_style",
        "focus" => "focus_style",
        "focus-visible" => "focus_visible_style",
        "when" => "style_when",
        _ => return Ok(None),
    };
    if !fork.peek(syn::token::Brace) {
        return Ok(None);
    }
    input.advance_to(&fork);
    let content;
    braced!(content in input);
    let inner = parse_declarations(&content, host)?.expand()?;
    // An optional `;` after the block.
    if input.peek(Token![;]) {
        input.parse::<Token![;]>()?;
    }
    let style = Ident::new("__style", Span::mixed_site());
    let method = format_ident!("{method}");
    Ok(Some(match condition {
        Some(condition) => quote!(#style.#method(#condition, #inner)),
        None => quote!(#style.#method(#inner)),
    }))
}

/// Try each property group in turn; the first group that knows the name parses it.
fn declaration(
    name: &str,
    span: Span,
    method: &str,
    input: ParseStream,
    host: &TokenStream,
) -> Result<Option<TokenStream>> {
    for group in [
        box_model::declaration,
        layout::declaration,
        grid::declaration,
        paint::declaration,
        text::declaration,
        motion::declaration,
    ] {
        if let Some(statement) = group(name, span, method, input, host)? {
            return Ok(Some(statement));
        }
    }
    Ok(None)
}
