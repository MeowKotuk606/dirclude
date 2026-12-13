Macro for embedding folders into binary with compression (brotli, zstd, gzip) and minification (for HTML, CSS, JS, XML and SVG (with optimization like in SVGO)) at compile time.

# Usage example

## Cargo.toml

```toml
[package]
name = "example"
version = "0.1.0"
edition = "2024"

[dependencies]
dirclude = { version = "0.1.0", features = ["full"] }

[build-dependencies]
dirclude_core = "0.1.0"
```

## build.rs

```rust
fn main() {
    dirclude_core::track_dirs();
}
```

## src/main.rs

```rust
use dirclude::{macros::include_dir, core::*};

static SRC: Dir = include_dir!(
    "src", // path (dir)
    1024,  // min file size for compression
    0.1,   // min compression percent (global)
    0.05,  // local min compression percent, e.g. if gzip compression gives 10% (0.1 global) compression, br needs give +5% to gzip (15% global in sum)

    // optional flags
    br,   // enables brotli (requires enabled "br" feature)
    gzip, // enables gzip (requires enabled "gzip" feature)
    zstd, // enables zstd (requires enabled "zstd" feature)
    minify, // enables all types of minify (requires enabled "minify" feature)
    minify_js, // enables JS minify (requires enabled "minify-js" feature)
    minify_css, // enables CSS minify (requires enabled "minify-css" feature)
    minify_svg, // enables SVG minify (requires enabled "minify-svg" feature)
    minify_xml, // enables XML minify (requires enabled "minify-xml" feature)
    minify_html, // enables HTML minify (requires enabled "minify-html" feature)
);

fn main() {
    let s = SRC("main.rs").unwrap().raw;
    let s = str::from_utf8(src).unwrap();
    println!("src/main.rs:\n\n{s}");
}
```

# Features

```
full   - enables all features
br     - enables brotli
gzip   - enables gzip
zstd   - enables zstd
minify - enables all types of minify
minify-js   - enables JS minify
minify-css  - enables CSS minify
minify-svg  - enables SVG minify
minify-xml  - enables XML minify
minify-html - enables HTML minify
```

# Compression settings

## gzip

```
compression: best (9)
```

## brotli

```
buffer_size: 4096
quality: 11
window: 22
```

## zstd

```
level: 22
```