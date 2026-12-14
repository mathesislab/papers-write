//! `#[papers_guard::command]`: `#[tauri::command]`, its body run under `papers_guard` so that a panic in it is an
//! error the page is answered with, rather than no answer (an async command: its task gone, the page waiting for
//! good) or the app ended (a command run on the main thread).
//!
//! A command that returns `Result<T, E>` keeps its type (`E` made from the message: `From<String>`); one that returns
//! `T` returns `Result<T, String>`, the same to the page when it works. The attribute's arguments go to
//! `tauri::command`.

use proc_macro::TokenStream;
use quote::quote;
use syn::{ItemFn, ReturnType, Type, parse_macro_input};

#[proc_macro_attribute]
pub fn command(attr: TokenStream, item: TokenStream) -> TokenStream {
    let attr = proc_macro2::TokenStream::from(attr);
    let mut f = parse_macro_input!(item as ItemFn);
    let name = f.sig.ident.to_string();
    let block = &f.block;
    let ret = match &f.sig.output {
        ReturnType::Default => None,
        ReturnType::Type(_, ty) => Some((**ty).clone()),
    };
    let result = ret.as_ref().is_some_and(is_result);
    let ret_ty = ret.clone().unwrap_or_else(|| syn::parse_quote!(()));
    // the body in a closure (an async block) of its own: its `return` and `?` stay its own
    let body = match (f.sig.asyncness.is_some(), result) {
        (false, true) => quote! { ::papers_guard::sync_result(#name, move || -> #ret_ty #block) },
        (false, false) => quote! { ::papers_guard::sync(#name, move || -> #ret_ty #block) },
        (true, true) => quote! { ::papers_guard::run_result(#name, async move { let r: #ret_ty = #block; r }).await },
        (true, false) => quote! { ::papers_guard::run(#name, async move { let r: #ret_ty = #block; r }).await },
    };
    if !result {
        f.sig.output = syn::parse_quote!(-> ::core::result::Result<#ret_ty, ::std::string::String>);
    }
    f.block = syn::parse_quote!({ #body });
    quote! {
        #[::tauri::command(#attr)]
        #f
    }
    .into()
}

/// The type is a `Result` (`Result<T, E>`, `std::result::Result<…>`; not an alias of another name).
fn is_result(ty: &Type) -> bool {
    matches!(ty, Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "Result"))
}
