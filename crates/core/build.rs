//! Turns `app.toml` into constants for the core.

use std::{env, error::Error, fs, path::PathBuf};

use app_config::AppConfig;
use proc_macro2::Span;
use quote::ToTokens;
use syn::{File, Ident, Item, ItemConst, Lit, LitInt, LitStr, Type, parse_quote};

fn main() -> Result<(), Box<dyn Error>> {
    let path = AppConfig::workspace_path();
    println!("cargo::rerun-if-changed={}", path.display());

    let app = AppConfig::load(&path)?.app;
    let text: Type = parse_quote!(&str);
    let number: Type = parse_quote!(u32);
    let file = File {
        shebang: None,
        attrs: Vec::new(),
        items: vec![
            constant("NAME", &text, &string(&app.name)),
            constant("ID", &text, &string(&app.id)),
            constant("VERSION", &text, &string(&app.version)),
            constant("BUILD", &number, &integer(app.build)),
        ],
    };

    let out = PathBuf::from(env::var("OUT_DIR")?).join("app.rs");
    fs::write(out, file.into_token_stream().to_string())?;
    Ok(())
}

/// `pub const NAME: KIND = VALUE;`
fn constant(name: &str, kind: &Type, value: &Lit) -> Item {
    let name = Ident::new(name, Span::call_site());
    let item: ItemConst = parse_quote!(pub const #name: #kind = #value;);
    Item::Const(item)
}

fn string(value: &str) -> Lit {
    Lit::Str(LitStr::new(value, Span::call_site()))
}

fn integer(value: u32) -> Lit {
    Lit::Int(LitInt::new(&value.to_string(), Span::call_site()))
}
