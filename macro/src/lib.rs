#![allow(unused_imports, unused_variables, dead_code)]

use proc_macro::TokenStream;
use quote::quote;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
use std::fs::File;
use std::io::Write;
#[cfg(feature = "minify-css")] use lightningcss::stylesheet::*;
#[cfg(feature = "minify-svg")] use oxvg_ast::serialize::Node;
use syn::{parse::{Parse, ParseStream}, Ident, Token, parse_macro_input, LitStr, LitInt};

fn float(input: ParseStream) -> syn::Result<f64> {
    let neg = input.parse::<Token![-]>().is_ok();
    let mut val: f64 = match input.parse::<syn::Lit>()? {
        syn::Lit::Float(f) => f.base10_parse()?,
        syn::Lit::Int(i) => i.base10_parse()?,
        _ => return Err(input.error("NaN")),
    };
    if neg { val = -val; }
    Ok(val)
}

fn int(input: ParseStream) -> syn::Result<i64> {
    let neg = input.parse::<Token![-]>().is_ok();
    let mut val: i64 = input.parse::<LitInt>()?.base10_parse()?;
    if neg { val = -val; }
    Ok(val)
}

struct Args {
    path: String,
    compr: f64,
    compr_sz: i64,
    compr_diff: f64,
    flags: Vec<String>,
}

impl Parse for Args {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let path = input.parse::<LitStr>()?.value();

        input.parse::<Token![,]>()?;
        let compr_sz = int(input)?;

        input.parse::<Token![,]>()?;
        let compr = float(input)?;

        input.parse::<Token![,]>()?;
        let compr_diff = float(input)?;

        let mut flags = Vec::new();
        while input.parse::<Token![,]>().is_ok() {
            if input.is_empty() { break; }
            let id = input.parse::<Ident>()?;
            let s = id.to_string();
            if !matches!(s.as_str(), "br" | "gzip" | "zstd" | "minify" | "minify_js" | "minify_css"  | "minify_svg" | "minify_xml" | "minify_html") {
                return Err(syn::Error::new_spanned(id, format!("Unknown flag: {s}")));
            }
            flags.push(s);
        }
        Ok(Args { path, compr, compr_sz, compr_diff, flags })
    }
}

fn bytes(b: &[u8]) -> proc_macro2::TokenStream {
    let lit = syn::LitByteStr::new(b, proc_macro2::Span::call_site());
    quote! { #lit as &[u8] }
}

fn opt_bytes(b: Option<Vec<u8>>) -> proc_macro2::TokenStream {
    match b {
        Some(b) => {
            let b = bytes(&b);
            quote! { Some(#b) }
        }
        None => quote! { None },
    }
}

/// Usage:
/// ```
/// include_dir!(
///     "www", // path (dir)
///     4096,  // min file size for compression
///     0.1,   // min compression percent (global)
///     0.05,  // local min compression percent, e.g. if gzip compression gives 10% (0.1 global) compression, br needs give +5% to gzip (15% global in sum)
///
///     // optional flags
///     br,   // enables brotli (requires enabled "br" feature)
///     gzip, // enables gzip (requires enabled "gzip" feature)
///     zstd, // enables zstd (requires enabled "zstd" feature)
///     minify, // enables all types of minify (requires enabled "minify" feature)
///     minify_js, // enables JS minify (requires enabled "minify-js" feature)
///     minify_css, // enables CSS minify (requires enabled "minify-css" feature)
///     minify_svg, // enables SVG minify (requires enabled "minify-svg" feature)
///     minify_xml, // enables XML minify (requires enabled "minify-xml" feature)
///     minify_html, // enables HTML minify (requires enabled "minify-html" feature)
/// )
/// ```
///
/// File changes tracked by [dirclude_core::track_dirs]
#[proc_macro]
pub fn include_dir(input: TokenStream) -> TokenStream {
    let args = parse_macro_input!(input as Args);
    let mf = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let target_dir = Path::new(&mf).join(&args.path).canonicalize().unwrap();
    dirclude_core::register_dir(&target_dir);
    let mut matches = Vec::new();
    let is_flag = |name: &str| { args.flags.iter().any(|f| f == name) };

    let flag_br = is_flag("br"); #[cfg(not(feature = "br"))] if flag_br { panic!("br feature disabled"); }
    let flag_gzip = is_flag("gzip"); #[cfg(not(feature = "gzip"))] if flag_gzip { panic!("gzip feature disabled"); }
    let flag_zstd = is_flag("zstd"); #[cfg(not(feature = "zstd"))] if flag_zstd { panic!("zstd feature disabled"); }

    let flag_minify = is_flag("minify");
    #[cfg(all(
        not(feature = "minify-js"),
        not(feature = "minify-css"),
        not(feature = "minify-svg"),
        not(feature = "minify-xml"),
        not(feature = "minify-html"),
    ))] if flag_minify { panic!("all minify features disabled"); }

    let minify_js = flag_minify || is_flag("minify_js"); #[cfg(not(feature = "minify-js"))] if !flag_minify && minify_js { panic!("minify-js feature disabled"); }
    let minify_css = flag_minify || is_flag("minify_css"); #[cfg(not(feature = "minify-css"))] if !flag_minify && minify_css { panic!("minify-css feature disabled"); }
    let minify_svg = flag_minify || is_flag("minify_svg"); #[cfg(not(feature = "minify-svg"))] if !flag_minify && minify_svg { panic!("minify-svg feature disabled"); }
    let minify_xml = flag_minify || is_flag("minify_xml"); #[cfg(not(feature = "minify-xml"))] if !flag_minify && minify_xml { panic!("minify-xml feature disabled"); }
    let minify_html = flag_minify || is_flag("minify_html"); #[cfg(not(feature = "minify-html"))] if !flag_minify && minify_html { panic!("minify-html feature disabled"); }

    for entry in walkdir::WalkDir::new(&target_dir).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            let abs_path = entry.path().canonicalize().unwrap();
            let abs_str = abs_path.to_str().unwrap();
            let rel_path = abs_path.strip_prefix(&target_dir).unwrap().to_str().unwrap().replace('\\', "/");
            let mut raw = fs::read(&abs_path).unwrap();

            let mime1 = tree_magic_mini::from_u8(&raw).to_string();
            let mime2 = mime_guess::from_path(&abs_path).first_or_octet_stream().to_string();
            let mime = if (mime1.starts_with("text/") || matches!(mime1.as_str(), "application/octet-stream" | "application/xml"))
                && mime2 != "application/octet-stream" { mime2 } else { mime1 };

            let rmin = minify(
                mime.as_str(),
                raw.as_slice(),
                minify_js,
                minify_css,
                minify_svg,
                minify_xml,
                minify_html);
            let rmod = rmin.is_some();
            if let Some(r) = rmin { raw = r; }

            let mtime = fs::metadata(&abs_path).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let hash = format!("{:x}", Sha256::digest(&raw));
            let etag = format!("\"{hash}\"");

            let can_compr = !raw.is_empty() && raw.len() as i64 >= args.compr_sz;
            let max_len = raw.len() as f64 * (1.0 - args.compr);
            let diff_bytes = raw.len() as f64 * args.compr_diff;
            let file = std::env::temp_dir().join(format!("compr_dirclude_{hash}"));

            let gz: Option<Vec<u8>> = if can_compr && flag_gzip {
                #[cfg(not(feature = "gzip"))] { None }
                #[cfg(feature = "gzip")]
                cache(file.with_extension("gz"), &raw, max_len, |raw| {
                    let mut v = Vec::new();
                    let mut enc = flate2::write::GzEncoder::new(&mut v, flate2::Compression::best());
                    Write::write_all(&mut enc, raw).ok()?;
                    enc.finish().ok()?;
                    Some(v)
                })
            } else { None };

            let br_bytes: Option<Vec<u8>> = if can_compr && flag_br {
                let limit = gz.as_ref().map_or(max_len, |g| g.len() as f64 - diff_bytes);
                #[cfg(not(feature = "br"))] { None }
                #[cfg(feature = "br")]
                cache(file.with_extension("br"), &raw, limit, |raw| {
                    let mut br = brotli::CompressorWriter::new(Vec::new(), 4096, 11, 22);
                    Write::write_all(&mut br, raw).ok()?;
                    Some(br.into_inner())
                })
            } else { None };

            let zstd: Option<Vec<u8>> = if can_compr && flag_zstd {
                let best_prev = [gz.as_ref(), br_bytes.as_ref()].into_iter().flatten().map(|x| x.len() as f64).reduce(f64::min);
                let limit = best_prev.map_or(max_len, |b| b - diff_bytes);
                #[cfg(not(feature = "zstd"))] { None }
                #[cfg(feature = "zstd")]
                cache(file.with_extension("zstd"), &raw, limit, |raw| {
                    zstd::encode_all(raw, 22).ok()
                })
            } else { None };

            let gz_tok = opt_bytes(gz);
            let br_tok = opt_bytes(br_bytes);
            let zstd_tok = opt_bytes(zstd);
            let raw_tok = if !rmod {
                quote! { include_bytes!(#abs_str) }
            } else { bytes(&raw) };

            matches.push(quote! {
                #rel_path => Some(::dirclude::core::Asset {
                    path: #rel_path,
                    mime: #mime,
                    etag: #etag,
                    mtime: #mtime,
                    raw: #raw_tok,
                    gzip: #gz_tok,
                    br: #br_tok,
                    zstd: #zstd_tok,
                }),
            });
        }
    }

    quote! {
        {
            move |path: &str| -> Option<::dirclude::core::Asset> {
                match path.trim_start_matches('/') {
                    #(#matches)*
                    _ => None,
                }
            }
        }
    }.into()
}

fn cache<F: FnOnce(&[u8]) -> Option<Vec<u8>>>(path: std::path::PathBuf, raw: &[u8], limit: f64, f: F) -> Option<Vec<u8>> {
    let ext = path.extension().unwrap().to_str().unwrap();
    let lim = path.with_extension(format!("{ext}.{limit}"));
    if fs::exists(&lim).unwrap_or(false) { return None; }
    if let Ok(r) = fs::read(&path) {
        return (r.len() as f64 <= limit).then_some(r);
    }
    let r = f(raw)?;
    if r.len() as f64 <= limit {
        let _ = fs::write(&path, &r);
        Some(r)
    } else {
        let _ = File::create_new(&lim);
        None
    }
}

fn minify(
    mime: &str,
    raw: &[u8],
    minify_js: bool,
    minify_css: bool,
    minify_svg: bool,
    minify_xml: bool,
    minify_html: bool,
) -> Option<Vec<u8>> {
    match mime {
        #[cfg(feature = "minify-html")] "text/html" if minify_html => {
            return Some(minify_html::minify(raw, &minify_html::Cfg {
                allow_noncompliant_unquoted_attribute_values: false,
                allow_optimal_entities: false,
                allow_removing_spaces_between_attributes: false,

                keep_closing_tags: false,
                keep_comments: false,
                keep_html_and_head_opening_tags: false,
                keep_input_type_text_attr: true,
                keep_ssi_comments: false,

                minify_css, minify_js,
                minify_doctype: true,

                preserve_brace_template_syntax: false,
                preserve_chevron_percent_template_syntax: false,

                remove_bangs: true,
                remove_processing_instructions: true,
            }));
        }
        #[cfg(feature = "minify-js")] "text/javascript" | "application/javascript" | "application/x-javascript" if minify_js => {
            let s = str::from_utf8(raw).ok()?;
            let a = oxc_allocator::Allocator::new();
            let t = oxc_span::SourceType::unambiguous();
            let r = oxc_parser::Parser::new(&a, s, t).parse();
            if !r.panicked && r.errors.is_empty() {
                let mut p = r.program;
                let o = oxc_minifier::MinifierOptions::default();
                let r = oxc_minifier::Minifier::new(o).minify(&a, &mut p);
                let o = oxc_codegen::Codegen::new().with_options(oxc_codegen::CodegenOptions {
                    single_quote: true,
                    minify: true,
                    comments: oxc_codegen::CommentOptions::disabled(),
                    indent_width: 0,
                    initial_indent: 0,
                    source_map_path: None,
                    indent_char: oxc_codegen::IndentChar::Space,
                }).with_scoping(r.scoping).with_private_member_mappings(r.class_private_mappings).build(&p);
                return Some(o.code.into_bytes());
            }
        }
        #[cfg(feature = "minify-css")] "text/css" if minify_css => {
            let s = str::from_utf8(raw).ok()?;
            let mut ss = StyleSheet::parse(s, ParserOptions::default()).ok()?;
            ss.minify(MinifyOptions::default()).ok()?;
            return ss.to_css(PrinterOptions {
                minify: true,
                ..PrinterOptions::default()
            }).map(|r| r.code.into_bytes()).ok();
        }
        #[cfg(feature = "minify-svg")] "image/svg+xml" if minify_svg => {
            let s = str::from_utf8(&raw).ok()?;
            return oxvg_ast::parse::roxmltree::parse(&s, |dom, a| {
                let jobs = oxvg_optimiser::Jobs::default();
                jobs.run(dom, &oxvg_ast::visitor::Info::new(a)).ok()?;
                dom.serialize().ok()
            }).ok()?.map(|r| r.into_bytes());
        }
        #[cfg(feature = "minify-xml")] "text/xml" | "application/xml" if minify_xml => {
            let d = iksel_core::Document::parse(raw, &Default::default()).ok()?;
            return iksel_core::minify(&d, iksel_core::MinifyOptions::default(),
                iksel_core::OperationLimits::default()).ok();
        }
        _ => {}
    };
    None
}